# Study 5 · Front end: HTML, CSS and JavaScript

This part covers the whole user interface. The interface is one file, `prototype/ui/index.html` (1,400 lines): CSS at the top, the page markup, then one `<script>` with about 1,000 lines of JavaScript. There is no framework and no build tool for it. At build time `prototype/build.rs` swaps six font placeholders for base64 font data and the Rust program embeds the result, so the finished exe serves the UI from memory. Two small files, `shell/index.html` and `tauri.conf.json`, belong to the Windows desktop window that wraps the page.

How to read it. The UI talks to the Rust server with `fetch`. Every screen is a function named `SCREENS.<ref>` (for example `SCREENS.B1` is the bank statement screen). A screen asks the server for data, builds an HTML string, puts it into the page, then attaches click handlers. If you know VBA: a screen is like a `UserForm_Initialize` that also draws its own controls, and `api()` is like calling a web service from a macro.

Code lines in this file are very long, because the author packs many statements on one line. All code blocks below are copied by `sed` from the file with no change and no wrapping, so a block can be wider than your screen. Scroll sideways, or read the numbered explanation under each block.

## Syntax primer: the JavaScript used in this file

| Syntax | Meaning | Example from this codebase |
|---|---|---|
| `"use strict";` | Turns on strict mode: silly mistakes (such as using an undeclared variable) become errors. | `"use strict";` |
| `const` / `let` | `const` names a value that is never re-assigned. `let` names a variable that may change. Like `Dim` in VBA, but there is no type. | `let S={},CUR="C1",CTX={};` |
| `{...}` object literal | A bag of named values, like a VBA `Dictionary` or a `Type`. `a.b` or `a["b"]` reads one. | `let S={},CUR="C1",CTX={};` |
| `[...]` array | An ordered list, like a column range. `.length` is the count. | `const f=["taxable","igst","cgst","sgst","cess"];` |
| Arrow function `x=>...` | A short unnamed function. `s=>expr` returns `expr`. `()=>{...}` with braces needs `return`. | `const $=s=>document.querySelector(s);` |
| `function name(){}` | A named function. `async function` returns a Promise and may use `await`. | `async function refresh(){S=await api("/api/state");rail();chrome();}` |
| Template literal | Text in backticks. `${expr}` inserts a value. It may span lines. Used to build HTML. | `` `<option value="${esc(n)}">` `` |
| Ternary `a?b:c` | One-line If/Else. They can be chained. | `const dir=dr?"Dr":cr?"Cr":"Any";` |
| `&&` and `||` | `a&&b` gives `b` only if `a` is truthy; `a||b` gives `b` when `a` is empty, 0, `""` or null. Used as a one-line If and as a default. | `o.onCheck&&o.onCheck();` and `R.route||"manual"` |
| `??` | Nullish coalescing: use the right side only when the left is `null` or `undefined` (0 and `""` stay). | `String(s??"")` |
| Optional chaining `a?.b` | Reads `b` only if `a` exists, else gives `undefined`. **This file does not use it.** It writes the same idea with `&&`. | `((r.tally&&r.tally.names)||[])` is the file's way of writing `r.tally?.names ?? []` |
| Destructuring | Pulls items out of an array or object into names, in a function header or a `const`. | `MENU.forEach(m=>m[2].forEach(([r,n])=>NAME[r]=n));` |
| Spread `...` | Copies the items of an array or object into a new one. | `{...x.form,account:a.account||x.form.account}` and `[...g.checked]` |
| `async` / `await` | `await` pauses the function until a Promise (a result that comes later) is ready. Only legal inside `async` functions. | `S=await api("/api/state");` |
| Promise | An object for a value that arrives later. `new Promise(res=>...)` is made ready by calling `res(value)`. | `return new Promise(res=>{const w=document.createElement("div");` |
| `fetch` | The browser call that sends an HTTP request. It returns a Promise of the response. | `const r=await fetch(path,o);` |
| `try{}catch(e){}` | Run code; if it throws, run the `catch` block instead. Like `On Error GoTo`. | `try{await SCREENS[CUR](v);}catch(e){` |
| `document.querySelector(css)` | Finds the first page element that matches a CSS selector. `querySelectorAll` finds all. Here `$` is a short name for it. | `const $=s=>document.querySelector(s);` |
| `element.innerHTML=` | Replaces what is inside an element by parsing a string as HTML. `insertAdjacentHTML` adds without replacing. | `$("#rail").innerHTML=MENU.map(` |
| `addEventListener` | Registers a function to run when an event (click, input, keydown) happens. | `$("#rail").addEventListener("click",e=>{const it=e.target.closest(".ri");if(it)go(it.dataset.go);});` |
| `el.onclick=fn` | Older way to register one handler. Setting it again replaces the earlier one. | `$("#theme").onclick=()=>{localStorage.vfTheme=H.dataset.theme==="dark"?"light":"dark";applyLook();};` |
| `e.target.closest(sel)` | From the clicked element, walks up the page tree to the nearest parent that matches. Lets one handler serve many rows. | `e.target.closest(".ri")` |
| `data-*` attributes | HTML attributes that carry your own values. JavaScript reads them as `el.dataset.name`. | `data-go="${r}"` in `rail()`, read as `it.dataset.go` |
| `array.map/filter/some/every/reduce` | `map` transforms each item; `filter` keeps some; `some`/`every` test; `reduce` folds to one value. | `const filt=t=>R.filter(r=>t==="all"||` and `.every(r=>g.checked.has(r[o.key]))` |
| `.join("")` | Glues an array of strings into one string. Used after `map` to build HTML. | ``(CTX.ledgers||[]).map(n=>`<option value="${esc(n)}">`).join("")`` |
| `Set` and `Map` | `Set` holds unique values (fast `has`). `Map` holds key to value pairs. | `new Set()` and `new Map(use.map(c=>[c,c.min]))` |
| Regular expression `/.../` | A text pattern. Used with `match`, `replace`, `test`. | `/^([<>=])([\d.,]+)$/` (inside `g.match`) and `location.hash.match(/t=([0-9a-f]+)/)` |
| `setTimeout` / `clearTimeout` | Run a function later, or cancel it. Cancel-then-set is a "debounce": wait until typing pauses. | `clearTimeout(SUGT);` and `SUGT=setTimeout(async()=>{` |
| `localStorage` | Small key-value store kept by the browser between runs. `sessionStorage` lasts until the window closes. | `localStorage.vfTheme` and `sessionStorage.vf` |
| IIFE `(async()=>{...})();` | A function defined and called at once. Used for start-up code. | `(async()=>{applyLook();if(!TOKEN){` |
| `===` | Strict equality: no type conversion. Always prefer it to `==`. | `H.dataset.theme==="dark"` |

## prototype/build.rs

**What it does:** Runs before the Rust compile. It reads `ui/index.html`, swaps six `{{NAME}}` placeholders for base64 text of the font files in `ui/fonts/`, and writes the result to Cargo's output folder. `src/main.rs` line 40 then embeds that file with `include_str!`. On Windows it also calls `tauri_build::build()` to attach the window icon and version data.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `b64` | 4–16 | Encodes bytes as base64 text by hand, so no extra crate is needed |
| `main` | 18–31 | Tells Cargo to re-run on UI changes, inlines the fonts, writes the page, runs the Windows shell build |

### prototype/build.rs: b64 (lines 4–16)

**Purpose:** `// turn font bytes into base64 text that can sit inside a CSS url(data:...)`

**Flow:**
```
bytes ──► take 3 bytes at a time ──► pack into one 24-bit number
      ──► cut into four 6-bit pieces ──► look each up in the 64-letter table
      ──► (last group short?) pad with "=" ──► append to output text
```

**Code (verbatim, lines 4–16 of build.rs):**
```rust
fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if ch.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}
```

**How it works, part by part:**
1. `fn b64(data: &[u8]) -> String` — a function taking a borrowed slice of bytes (`&[u8]`, a read-only view) and returning an owned `String`.
2. `const T: &[u8; 64] = b"ABC…/"` — the 64 base64 letters as a byte array. The `b"…"` prefix makes a byte string.
3. `String::with_capacity(...)` — reserves memory for the output so the string does not grow in small steps. Base64 is about 4/3 the size of the input.
4. `for ch in data.chunks(3)` — loops over the data in groups of up to 3 bytes. The last group may have 1 or 2 bytes.
5. `let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];` — builds a 3-byte array. `ch.get(1)` returns an `Option` (a value that may be missing); `unwrap_or(&0)` swaps a missing byte for zero; the `*` reads through the reference.
6. `let n = ((b[0] as u32) << 16) | …` — `as u32` widens a byte. `<<` shifts bits left. `|` joins the pieces into one 24-bit number.
7. `out.push(T[(n >> 18) as usize & 63] as char);` — shifts right to pick the top 6 bits, `& 63` keeps only 6 bits, uses the result as a table index, and turns the byte into a `char`. Three more `push` lines do the other three 6-bit pieces.
8. `if ch.len() > 1 { … } else { '=' }` — when the group had fewer than 3 bytes, the last one or two output letters become `=` padding. In Rust `if … else …` is an expression that gives a value.

**To change it safely:**
- The font names in `main` and the placeholders in the CSS (`{{MONT}}`, `{{UB400}}` …) must stay in step. A missing placeholder is silently ignored by `replace`.
- Base64 output is also easy to test: encode a known string and compare with any online encoder.

### prototype/build.rs: main (lines 18–31)

**Purpose:** `// inline the fonts into the single UI page and, on Windows, build the Tauri shell`

**Flow:**
```
cargo build ──► read ui/index.html ──► for each of 6 fonts:
                                          read ui/fonts/<name>.woff2 ──► b64 ──► replace {{KEY}}
            ──► write $OUT_DIR/index.html ──► Windows target? ──yes──► tauri_build::build()
```

**Code (verbatim, lines 18–31 of build.rs):**
```rust
fn main() {
    println!("cargo:rerun-if-changed=ui");
    let mut html = fs::read_to_string("ui/index.html").expect("ui/index.html");
    for (k, f) in [("MONT", "Montserrat-var"), ("UB400", "Ubuntu-400"), ("UB500", "Ubuntu-500"), ("UB700", "Ubuntu-700"), ("UM400", "UbuntuMono-400"), ("UM700", "UbuntuMono-700")] {
        let bytes = fs::read(format!("ui/fonts/{f}.woff2")).expect("font file");
        html = html.replace(&format!("{{{{{k}}}}}"), &b64(&bytes));
    }
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("index.html");
    fs::write(out, html).unwrap();
    // Windows: the Tauri desktop shell (window, icon, version resource)
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        tauri_build::build();
    }
}
```

**How it works, part by part:**
1. `println!("cargo:rerun-if-changed=ui");` — a message to Cargo: re-run this script when anything in `ui/` changes. Without it, edits to `index.html` would not trigger a rebuild.
2. `fs::read_to_string("ui/index.html").expect("ui/index.html")` — reads the page into a `String`. `expect` stops the build with that message if the read fails.
3. `for (k, f) in [("MONT", "Montserrat-var"), …]` — loops over a list of pairs. `(k, f)` unpacks each pair into a placeholder key and a file stem.
4. `fs::read(format!("ui/fonts/{f}.woff2"))` — reads the font as bytes. `format!("…{f}…")` builds text; `{f}` inserts the variable.
5. `html.replace(&format!("{{{{{k}}}}}"), &b64(&bytes))` — `{{{{` is how `format!` writes a literal `{{`. So it searches for `{{MONT}}` and swaps in the base64 text. `html` is re-assigned each time.
6. `Path::new(&env::var("OUT_DIR").unwrap()).join("index.html")` — builds the output path inside Cargo's private folder. `unwrap()` stops if the variable is missing.
7. `fs::write(out, html).unwrap();` — saves the finished page.
8. `if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")` — only when building for Windows, run `tauri_build::build()`.

**To change it safely:**
- Adding a font means: a new woff2 in `ui/fonts/`, a new tuple in the list, and a new `@font-face` rule with its `{{KEY}}` in the CSS.
- `src/main.rs` line 40 must keep reading `OUT_DIR/index.html`; a rename here breaks it.

## prototype/shell/index.html

**What it does:** A one-line placeholder page named in `tauri.conf.json` as `frontendDist`. Tauri insists on a front-end folder to build the window shell. The real UI is not this file: the Rust server serves `ui/index.html` over a local address and the desktop window opens that.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| whole file | 1 | Shows "VoucherFlow is starting…" if the window ever loads before the server answers |

### prototype/shell/index.html: placeholder page (lines 1–1)

**Purpose:** `<!-- a stand-in page so the Tauri build has a front-end folder -->`

**Flow:**
```
window opens ──► (normally) is pointed at the local server ──► real UI
              └─► (if shown first) this one line of text
```

**Code (verbatim, lines 1–1 of shell/index.html):**
```html
<!DOCTYPE html><html><head><meta charset="utf-8"><title>VoucherFlow</title></head><body>VoucherFlow is starting…</body></html>
```

**How it works, part by part:**
1. `<!DOCTYPE html>` — tells the browser to use modern standards mode.
2. `<html><head><meta charset="utf-8"><title>VoucherFlow</title></head>` — the head: text encoding and the window title.
3. `<body>VoucherFlow is starting…</body>` — the visible text. The `…` needs the UTF-8 declaration above.

**To change it safely:**
- Keep it tiny. Nothing here is styled and nothing links to the real UI.

## prototype/tauri.conf.json

**What it does:** Settings for the Tauri desktop shell (Windows only). It sets the product name, the version `0.5.0`, an app identifier, the front-end folder, the icons, and says that no window is created by the config (`"windows": []`), so Rust code opens the window itself.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `productName`, `version`, `identifier` | 3–5 | Name shown by Windows, release number, reverse-domain app id |
| `build.frontendDist` | 6 | Folder with the placeholder page (`shell`) |
| `app.windows`, `withGlobalTauri`, `security` | 7–11 | No window from config; no JavaScript bridge; no content security policy |
| `bundle` | 12 | Installer packaging off; icon files listed |

### prototype/tauri.conf.json: whole file (lines 1–13)

**Purpose:** `// describe the desktop shell: name, version, icon, and an empty window list`

**Flow:**
```
Tauri reads tauri.conf.json ──► name/version/icon for the exe
                            ──► windows = [] ──► Rust creates the window in code
                            ──► frontendDist = shell ──► placeholder page only
```

**Code (verbatim, lines 1–13 of tauri.conf.json):**
```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "VoucherFlow",
  "version": "0.5.0",
  "identifier": "app.voucherflow.desktop",
  "build": { "frontendDist": "shell" },
  "app": {
    "windows": [],
    "withGlobalTauri": false,
    "security": { "csp": null }
  },
  "bundle": { "active": false, "icon": ["icons/icon.ico", "icons/icon.png"] }
}
```

**How it works, part by part:**
1. `"$schema": …` — a link that lets an editor check and autocomplete this file.
2. `"version": "0.5.0"` — the number Windows shows in the file properties. Keep it equal to the Cargo version.
3. `"build": { "frontendDist": "shell" }` — the placeholder folder from the previous section.
4. `"app": { "windows": [], … }` — an empty list: the Rust code opens a window on the local server address.
5. `"withGlobalTauri": false` — the page gets no Tauri JavaScript API. The UI only talks to the server by `fetch`, which keeps it identical in a browser and in the window.
6. `"security": { "csp": null }` — no Content Security Policy. The page loads only itself, plus data-URI fonts.
7. `"bundle": { "active": false, "icon": […] }` — no installer is built; the icons go into the exe.

**To change it safely:**
- Change the version here and in `Cargo.toml` together.
- Turning `csp` on would need a policy that allows the inline `<script>` and `data:` fonts, or the UI will not run.

## prototype/ui/index.html

**What it does:** The whole user interface: styles, page frame, and all screens. A left rail lists the screens by code (C1, P3, B1 …). `go(ref)` draws one screen into the main area by calling `SCREENS[ref]`. Screens fetch data with `api()`, build HTML strings, and wire up buttons. Colours, fonts and spacing come from CSS variables, so the dark theme and the accent colour change by switching a few attributes. The file ends with the Ctrl+K / Ctrl+F bar and the start-up code.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| CSS: font faces, `:root` tokens, dark/accent/density overrides | 8–39 | Fonts (placeholders), colour and size variables, theme switches |
| CSS: base, top bar, rail, grid, drawer, dialogs, palette, help | 41–299 | All layout and look rules |
| Body markup (`.app`: top bar, rail, main, status bar) | 301–326 | The empty page frame that JavaScript fills |
| `TOKEN` | 330 | Reads the session key from the URL and keeps it in `sessionStorage` |
| `api` | 331–336 | Sends every request to the Rust server with the key; throws on error |
| `esc`, `inr`, `dmy`, `$` | 337–341 | HTML escaping, Indian money format from paise, date format, selector shortcut |
| `S`, `CUR`, `CTX` | 342 | Server state, current screen code, UI memory (tabs, filters, ledger list) |
| `toast` | 343 | Small message at the bottom right |
| `splitDlg` | 344–362 | Dialog to split one bank row across several ledgers |
| `dlg` | 363–366 | Generic modal dialog that returns a Promise |
| `run` | 367 | Runs an async action, shows a success or error toast |
| `MENU`, `NAME` | 370–380 | The screen list for the rail and the code-to-name lookup |
| `rail` + its two listeners | 381–390 | Draws the left menu with counters; click and Enter go to a screen |
| `refresh`, `chrome` | 391–398 | Reload server state; update top bar pills and status bar |
| `go` | 399–404 | Open a screen, with a guard when no client is open |
| `head`, `why` | 405–410 | Screen header block; small grey hint text |
| `GID`, `Grid` | 413–468 | The data table: fitted columns, frozen panes, selection, filter |
| `workLayout`, `tabsHtml`, `wireTabs` | 469–476 | Frame for grid screens: command bar, tabs, grid, evidence drawer |
| `TK`, `tkCol`, `DONE` | 477–479 | Posting status symbols, the tick column, "finished" test |
| `postFlow`, `checkPanel` | 481–502 | Post/export dialog flow; voucher preview and checks panel |
| ledger suggestion listener, `ledgerList`, `loadLedgers` | 503–508 | Typing in a ledger box asks the server for suggestions |
| `SCREENS` | 511 | The table of screen functions (empty object at first) |
| `SCREENS.C1` / `C2` / `C3`, `mastersPanel` | 513–590 | Clients; import inbox; ledger map and masters |
| `docScreen`, `SCREENS.P1` / `P2` | 592–641 | Sales and purchases (one factory makes both) |
| `BK`, `SCREENS.P3` / `P4` / `P5` | 643–706 | GSTR-2B reconciliation; GSTR-1/3B working; rate-wise ledger map |
| `SCREENS.L5` | 708–727 | Global rules shared across clients |
| `bankCols`, `ruleFromFilter`, `SCREENS.B1` | 729–795 | Bank grid columns; rule from a filter; bank statement screen |
| `SCREENS.B2` / `B4` / `B3` / `L4` | 797–876 | Suspense groups; bank formats; statement checks; learner health |
| `after` + three `after(...)` calls | 878–895 | Add extra sections to B4, C2 and C1 after they draw |
| `mk`, `HELP`, `helpFor`, `SCREENS.H1` | 897–1102 | Help: sample-screen drawing, help topics, topic lookup, help screen |
| `addQuery`, `SCREENS.Q1` | 1104–1124 | Client query register |
| `SCREENS.L1` / `L2` / `L3` | 1126–1161 | Client rules; proposals; rule library |
| `SCREENS.S1`, `portalCollect`, `portalRun` | 1163–1237 | GST portal route and the guided portal session |
| `SCREENS.S2` / `S3` / `S4` / `S5` | 1238–1322 | Tally; Zoho; AI corner; sign-off and backups |
| `dlPath`, `dl`, `repInto`, `RDESC`, `REXTRA`, `readBack` | 1325–1352 | File download helpers and the report table |
| `SCREENS.R1`…`R15` (one loop) | 1353–1363 | All fifteen report screens from one function |
| `H`, `contrast`, `applyLook` and top-bar handlers | 1365–1375 | Theme, accent, density, Quit |
| `palette`, key handlers | 1376–1393 | Ctrl+K / Ctrl+F bar, F1 help |
| start-up IIFE | 1395–1397 | Apply look, check the key, load state, open the first screen |

**Grouped table of every screen function** (all are `SCREENS.<ref>`; ★ = has its own code part below):

| Ref | Screen | Lines | Ref | Screen | Lines |
|---|---|---|---|---|---|
| C1 ★ | Clients | 513–529 | L1 ★ | Rules | 1126–1140 |
| C2 ★ | Import inbox | 531–556 | L2 ★ | Proposals (bulk decisions) | 1141–1155 |
| C3 ★ | Ledger map | 558–570 | L3 ★ | Rule library | 1156–1161 |
| P1, P2 ★ | Sales, Purchases (`docScreen`) | 592–641 | L4 ★ | Learner health | 858–876 |
| P3 ★ | GSTR-2B reconciliation | 644–682 | L5 ★ | Global rules | 708–727 |
| P4 ★ | GSTR-1 & 3B working | 684–686 | S1 ★ | GST portal | 1163–1210 |
| P5 ★ | Rate-wise ledger map | 687–706 | S2 ★ | Tally connection | 1238–1257 |
| B1 ★ | Bank statement | 752–795 | S3 ★ | Zoho connection | 1258–1272 |
| B2 ★ | Suspense groups | 797–813 | S4 ★ | AI corner | 1273–1300 |
| B3 ★ | Statement checks | 837–856 | S5 ★ | Sign-off & backups | 1302–1322 |
| B4 ★ | Bank formats | 815–836 | H1 ★ | Help | 1094–1102 |
| Q1 ★ | Query register | 1108–1124 | R1–R15 ★ | Reports (one loop) | 1353–1363 |

### prototype/ui/index.html: CSS tokens and page skeleton (lines 16–39 and 301–326)

**Purpose:** `// define the colours, fonts and sizes once as variables, and lay out the empty page frame`

**Flow:**
```
:root variables (light) ──► html[data-theme=dark] overrides ──► html[data-accent=…] overrides
          │                                                       │
          └───────── every rule uses var(--name) ◄────────────────┘
page frame:  top bar (52px) ─ rail (224px) + main ─ status bar (28px)
JavaScript fills #rail, #view, #status; buttons in the top bar are wired at the end of the script
```

**Code (verbatim, lines 16–39 of prototype/ui/index.html):**

```css
:root{
  --canvas:#F4F3F2; --surface:#FFFFFF; --sunk:#F9F8F8; --bind:#FBFAF9;
  --ink:#26131F; --ink2:#6B5E66; --ink3:#766A70;
  --line:#E2DDDA; --line2:#EFECEA;
  --edit:#FFFAE8; --sel:#F7F0F4;
  --ok:#3B7D3A; --diff:#A86400; --open:#B3261E;
  --accent:#E95420;
  --f-head:"Ubuntu",Arial,sans-serif; --f-body:"Montserrat",Arial,sans-serif; --f-num:"Ubuntu Mono",Consolas,monospace;
  --row:30px;
}
html[data-accent=aubergine]{--accent:#77216F}
html[data-accent=slate]{--accent:#2F6F8F}
html[data-theme=dark]{
  --canvas:#17121A; --surface:#201A22; --sunk:#1B161D; --bind:#E9E4E7;
  --ink:#EDE6EA; --ink2:#B4A9AF; --ink3:#9C9196;
  --line:#3A3138; --line2:#2C252B;
  --edit:#3A3320; --sel:#30232D;
  --ok:#7BC47A; --diff:#E0A54A; --open:#EF7A70;
  color-scheme:dark;
}
html[data-theme=dark][data-accent=orange]{--accent:#F07A4E}
html[data-theme=dark][data-accent=aubergine]{--accent:#C46BBB}
html[data-theme=dark][data-accent=slate]{--accent:#5FA3C4}
html[data-density=compact]{--row:25px}
```

**Code (verbatim, lines 301–326 of prototype/ui/index.html), the page frame and the start of the script:**
```html
<body>
<div class="app">
  <header class="top">
    <span class="mark">VoucherFlow</span>
    <button class="ws" id="wsBtn" title="Change client (C1)">No client open</button>
    <label class="search" title="Go to a screen or find data (Ctrl+K; Ctrl+F to find)"><span>⌕</span><input id="qk" placeholder="Go to screen or find…" readonly><span class="kbd">Ctrl K</span></label>
    <span class="grow"></span>
    <span class="pill" id="pTally"><i class="off"></i>Tally · not checked</span>
    <span class="pill" id="pAI"><i class="off"></i>AI · off</span>
    <span class="pill" id="pChain"><i></i>Audit chain</span>
    <span class="sw" id="sw" title="Accent colour for lines">
      <button data-a="orange" style="background:#E95420" aria-label="Orange accent"></button>
      <button data-a="aubergine" style="background:#77216F" aria-label="Aubergine accent"></button>
      <button data-a="slate" style="background:#2F6F8F" aria-label="Slate accent"></button>
      <input type="color" id="custom" value="#E95420" aria-label="Custom accent"><span class="warnc" id="cwarn"></span>
    </span>
    <button class="tb" id="theme">Dark</button>
    <button class="tb" id="dens">Compact</button>
    <button class="tb" id="quit" title="Close VoucherFlow">Quit</button>
  </header>
  <div class="body">
    <nav class="rail" id="rail"></nav>
    <main class="main" id="view"></main>
  </div>
  <footer class="status" id="status"></footer>
</div>
```

**How it works, part by part:**
1. `:root{ --canvas:#F4F3F2; … }` — `:root` is the page itself. Names that start with `--` are CSS variables. `#F4F3F2` is a hex colour (red, green, blue in two hex digits each). Think of them as named cells in a settings sheet.
2. `--f-head`, `--f-body`, `--f-num` — three font stacks. If the first font is missing the next one is used. `--f-num` is a monospace font so money columns line up.
3. `--row:30px` — the height of a grid row. `html[data-density=compact]{--row:25px}` (line 39) overrides it. The selector `html[data-density=compact]` means "the `<html>` element whose attribute `data-density` equals `compact`".
4. `html[data-accent=aubergine]{--accent:#77216F}` — changing one attribute on `<html>` changes the accent everywhere. JavaScript in `applyLook()` does exactly that.
5. `html[data-theme=dark]{ … color-scheme:dark; }` — redefines the same variable names with dark values. No other rule needs to change.
6. `var(--ink)` (used in later rules) — reads a variable. This is why one `toggle` of an attribute re-colours the whole app.
7. `<html lang="en" data-theme="light" data-accent="orange" data-density="comfort">` — the starting attribute values. `data-*` attributes are free for the app to use.
8. `<div class="app">` with `<header class="top">` — a CSS grid with three rows (`52px 1fr 28px`, set in the `.app` rule at line 48): top bar, middle, status bar.
9. `<button class="ws" id="wsBtn">` — `class` is for styling and grouping; `id` is a unique name that JavaScript finds with `$("#wsBtn")`.
10. `<input id="qk" … readonly>` — the Ctrl+K bar in the top bar. It is read-only: focusing it opens the real palette (line 1390).
11. `<span class="pill" id="pTally"><i class="off"></i>…` — status pills. `<i>` is drawn as a small coloured dot by CSS.
12. `<div class="sw" id="sw">` with three round buttons and `<input type="color">` — accent choices. `data-a="orange"` carries the choice name; `aria-label` is text for screen readers.
13. `<nav class="rail" id="rail">` and `<main class="main" id="view">` — the two empty containers. `rail()` fills the first, `go()` fills the second.
14. `<footer class="status" id="status">` — filled by `chrome()`.
15. `<script>` and `"use strict";` — start of all the JavaScript. It is inline, so the page needs no other file.

**To change it safely:**
- Add new colours as variables in all three places (light, dark, and the accents if needed) or dark mode will show a light patch.
- IDs such as `rail`, `view`, `status`, `qk`, `theme`, `dens`, `quit` are used by `$("#…")` calls later. Renaming one needs a search for `#name`.

### prototype/ui/index.html: session key and api() (lines 330–336)

**Purpose:** `// read the session key once, and send every server request with it`

**Flow:**
```
page opens at http://127.0.0.1:PORT/#t=KEY
   │
   ▼
TOKEN: key in URL? ──yes──► save in sessionStorage, strip it from the address bar
                     └─no──► use the one already saved (or "")
api(path, body):  no body? GET : POST + JSON ──► fetch ──► read JSON ──► ok? return it : throw Error(message)
```

**Code (verbatim, lines 332–338 of ui/index.html):**
```javascript
const TOKEN=(()=>{const m=location.hash.match(/t=([0-9a-f]+)/);if(m){sessionStorage.vf=m[1];history.replaceState(null,"",location.pathname);}return sessionStorage.vf||"";})();
async function api(path,body,raw){
  const o={method:body===undefined?"GET":"POST",headers:{"X-VF-Token":TOKEN}};
  if(body!==undefined){o.body=raw?body:JSON.stringify(body);if(!raw)o.headers["Content-Type"]="application/json";}
  const r=await fetch(path,o);const j=await r.json().catch(()=>({error:"No readable answer from VoucherFlow"}));
  if(!r.ok)throw new Error(j.error||("HTTP "+r.status));return j;
}
```

**How it works, part by part:**
1. `location.hash.match(/t=([0-9a-f]+)/)` — `location.hash` is the part of the address after `#`. The regular expression `t=([0-9a-f]+)` finds `t=` followed by hex digits; the brackets capture the digits as `m[1]`. The Rust shell opens `http://127.0.0.1:{port}/#t={token}`.
2. `sessionStorage.vf=m[1];history.replaceState(null,"",location.pathname);` — keeps the key for this window only, then rewrites the address bar without the key so it is not left in view or history.
3. `return sessionStorage.vf||"";` — the whole thing is `(()=>{ … })()`, an IIFE (a function run at once) that gives `TOKEN` its value. With no key, `TOKEN` is `""` and the start-up code shows "Start VoucherFlow from its program file".
4. `async function api(path,body,raw)` — `async` means it returns a Promise and can use `await`. `body` is undefined for a read. `raw` means "send the bytes as they are" (file uploads).
5. `method:body===undefined?"GET":"POST"` — a ternary: no body means GET, else POST.
6. `headers:{"X-VF-Token":TOKEN}` — the server refuses a call without this header.
7. `o.body=raw?body:JSON.stringify(body);` — a raw upload is sent as is; anything else becomes JSON text. `Content-Type` is set only for JSON.
8. `const r=await fetch(path,o);` — sends the request and waits for the response headers.
9. `await r.json().catch(()=>({error:"No readable answer from VoucherFlow"}))` — reads the body as JSON. If that fails, `.catch` supplies a stand-in object. The extra brackets `({…})` stop JavaScript reading `{` as a function block.
10. `if(!r.ok)throw new Error(j.error||("HTTP "+r.status));return j;` — a failed status (400, 500 …) becomes an exception carrying the server's message. Callers either catch it or pass it through `run()`.

**To change it safely:**
- Every screen depends on `api()`. Keep its return value (parsed JSON) and its throw-on-error behaviour.
- The token rule is enforced in Rust (`src/main.rs`); a new request that skips `api()` (like the `fetch` calls for file bytes in C1 and B4) must add the header or the `&t=` query value by hand.

### prototype/ui/index.html: small helpers: esc, inr, dmy, $, state (lines 337–343)

**Purpose:** `// escape text for HTML, format paise as Indian rupees, format dates, shorten querySelector`

**Flow:**
```
esc("<b>&")  ──► "&lt;b&gt;&amp;"      (safe to put inside HTML)
inr(1234567) ──► "12,345.67"           (paise in, rupees with lakh commas out)
dmy("2026-04-15") ──► "15-04-2026"
```

**Code (verbatim, lines 339–345 of ui/index.html):**
```javascript
const esc=s=>String(s??"").replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
function inr(p){if(p===null||p===undefined||p==="")return "";p=Number(p);const neg=p<0;p=Math.abs(p);let s=String(Math.floor(p/100));const ps=String(p%100).padStart(2,"0");
  if(s.length>3){s=s.slice(0,-3).replace(/\B(?=(\d{2})+(?!\d))/g,",")+","+s.slice(-3);}return (neg?"-":"")+s+"."+ps;}
const dmy=iso=>iso&&iso.length>=10?iso.slice(8,10)+"-"+iso.slice(5,7)+"-"+iso.slice(0,4):(iso||"");
const $=s=>document.querySelector(s);
let S={},CUR="C1",CTX={};
function toast(t,err){const d=document.createElement("div");d.className="toast"+(err?" err":"");d.textContent=t;document.body.appendChild(d);setTimeout(()=>d.remove(),err?7000:3800);}
```

**How it works, part by part:**
1. `const esc=s=>String(s??"").replace(/[&<>"']/g,c=>({…}[c]))` — turns any value into text (`??""` makes `null` empty), then replaces each of the five risky characters with its HTML entity. The object `{"&":"&amp;",…}` is used as a lookup table: `{…}[c]` picks the entry for character `c`. **Every value from the server must pass through `esc()` before it goes into a template**, otherwise a narration containing `<script>` would run.
2. `function inr(p)` — money arrives as integer paise (100 paise = ₹1), never as a decimal, so there are no rounding errors. `p===null||p===undefined||p===""` returns empty text for a blank cell.
3. `const neg=p<0;p=Math.abs(p);` — remember the sign, work with the positive value.
4. `String(Math.floor(p/100))` is the rupees; `String(p%100).padStart(2,"0")` is the paise padded to two digits (`5` becomes `05`).
5. `s.slice(0,-3).replace(/\B(?=(\d{2})+(?!\d))/g,",")+","+s.slice(-3)` — Indian grouping: the last three digits stay together, and the rest are grouped in twos. The regex `\B(?=(\d{2})+(?!\d))` means "a position inside a number that is followed by pairs of digits up to the end". `g` means all matches.
6. `const dmy=iso=>…iso.slice(8,10)+"-"+iso.slice(5,7)+"-"+iso.slice(0,4)` — cuts `YYYY-MM-DD` into pieces and joins them as `DD-MM-YYYY`. `slice(a,b)` takes characters a up to (not including) b.
7. `const $=s=>document.querySelector(s);` — the shorthand used everywhere: `$("#rail")` finds the element with `id="rail"`.
8. `let S={},CUR="C1",CTX={};` — three global variables. `S` holds the last `/api/state` answer (client meta, counts, user). `CUR` is the open screen code. `CTX` remembers UI choices between screen redraws: the selected tab, the filter text (`CTX["q_B1"]`), the ledger list, the chosen bank account.

**To change it safely:**
- Never remove `esc()` from a template to "fix" an entity showing on screen; fix the data instead.
- `inr()` assumes paise. A field that is already in rupees must be multiplied by 100 on the server.

### prototype/ui/index.html: toast, dlg and run (lines 343, 363–367)

**Purpose:** `// show a message, show a dialog and wait for the answer, and run an action with an error message`

**Flow:**
```
run(fn, okMsg) ──► await fn() ──ok──► toast(okMsg) ──► return result
                         └─throws──► toast(error, red) ──► return null
dlg(title, html, buttons) ──► build overlay ──► user clicks a button
        ──► collect every [data-f] value ──► remove overlay ──► Promise resolves {v, form} (or null)
```

**Code (verbatim, lines 365–369 of ui/index.html):**
```javascript
function dlg(title,html,buttons){return new Promise(res=>{const w=document.createElement("div");w.className="scrim";
  w.innerHTML=`<div class="dlg" role="dialog" aria-modal="true" aria-label="${esc(title)}"><h3>${esc(title)}</h3><div class="in">${html}</div><div class="ft"></div></div>`;
  const ft=w.querySelector(".ft");(buttons||[["Close",null,1]]).forEach(([l,v,pri])=>{const b=document.createElement("button");b.className="btn"+(pri?" pri":"");b.textContent=l;b.onclick=()=>{const form={};w.querySelectorAll("[data-f]").forEach(x=>form[x.dataset.f]=x.value);w.remove();res(v===null?null:{v,form});};ft.appendChild(b);});
  w.addEventListener("keydown",e=>{if(e.key==="Escape"){w.remove();res(null);}});document.body.appendChild(w);(w.querySelector("input,textarea,select")||ft.lastChild).focus();});}
async function run(fn,okMsg){try{const r=await fn();if(okMsg)toast(typeof okMsg==="function"?okMsg(r):okMsg);return r;}catch(e){toast(e.message,1);return null;}}
```

**Code (verbatim, line 343 of prototype/ui/index.html), `toast`:**
```javascript
function toast(t,err){const d=document.createElement("div");d.className="toast"+(err?" err":"");d.textContent=t;document.body.appendChild(d);setTimeout(()=>d.remove(),err?7000:3800);}
```

**How it works, part by part:**
1. `function toast(t,err)` (line 343) — makes a `div`, sets its class to `toast` (plus `err` for red), puts text in with `textContent` (which is never read as HTML), adds it to the page and removes it after 3.8 s, or 7 s for an error. `setTimeout(()=>d.remove(),…)` schedules the removal.
2. `function dlg(title,html,buttons){return new Promise(res=>{…})}` — a dialog is shown, and the caller does `const x=await dlg(...)`. The Promise is settled later by calling `res(value)` when a button is pressed. This lets a screen read like a script: ask, wait, continue.
3. `w.className="scrim"` and the `innerHTML` template — the `scrim` is the dark full-screen layer; inside is the `.dlg` box with `role="dialog" aria-modal="true"` for screen readers. `html` is trusted markup from the caller; `title` is escaped.
4. `(buttons||[["Close",null,1]]).forEach(([l,v,pri])=>{…})` — each button is a small array `[label, value, primary?]`. The parameters `([l,v,pri])` destructure it. The default is one Close button.
5. `w.querySelectorAll("[data-f]").forEach(x=>form[x.dataset.f]=x.value);` — on any click, every input that carries `data-f="name"` is copied into a `form` object, keyed by that name. So `<input data-f="ledger">` arrives as `x.form.ledger`.
6. `w.remove();res(v===null?null:{v,form});` — closes the dialog; resolves `null` for Cancel (button value `null`) or `{v,form}` for others. Callers check `if(!x)return;` then use `x.v` (which button) and `x.form`.
7. `w.addEventListener("keydown",e=>{if(e.key==="Escape"){w.remove();res(null);}});` — Esc cancels.
8. `(w.querySelector("input,textarea,select")||ft.lastChild).focus();` — puts the cursor in the first field, or on the last button.
9. `async function run(fn,okMsg)` — wraps the pattern used all over the file: `try{ const r=await fn(); toast OK; return r }catch(e){ toast(e.message,1); return null }`. `okMsg` may be a string or a function of the result (`typeof okMsg==="function"?okMsg(r):okMsg`). Because it returns `null` on failure, screens write `if(await run(...)){…}`.

**To change it safely:**
- `dlg` returns `null` for Cancel and Esc; keep that, because callers test `if(!x)return;`.
- New inputs in a dialog need `data-f="name"` to be collected. A checkbox needs its `value` set by hand (see the `spRule` line in `splitDlg`), because `x.value` of a checkbox is fixed.

### prototype/ui/index.html: splitDlg (lines 344–362)

**Purpose:** `// ask the user to share one bank row across several ledgers, with a live "left to split" check`

**Flow:**
```
splitDlg(row) ──► GET existing split lines ──► build table of ledger / amount / cost centre inputs
   ┌──────────────────────────────────────────────────────────────┐
   ▼                                                              │
 show dialog (typing updates "Left to split")                     │
   ├─ Cancel ──► return                                           │
   ├─ Remove ──► POST split/clear ──► done()                      │
   └─ Save ──► POST split ──► ok? done() : toast error ───────────┘ (loop again, keep the user's input)
```

**Code (verbatim, lines 346–364 of ui/index.html):**
```javascript
async function splitDlg(r,done){
  const cur=await api("/api/bank/split?id="+r.id);const tot=(r.debit||r.credit);
  let L=cur.lines.length?cur.lines.map(x=>({ledger:x.ledger,amount:(x.amount/100).toFixed(2),cc:x.cc})):[{ledger:r.ledger==="Suspense"||r.ledger==="(Split)"?"":r.ledger,amount:"",cc:""},{ledger:"",amount:"",cc:""}];
  for(;;){
    const rowsH=L.map((x,k)=>`<tr><td><input data-f="l${k}" list="ledl" value="${esc(x.ledger)}" aria-label="Ledger ${k+1}"></td><td><input data-f="a${k}" value="${esc(x.amount)}" inputmode="decimal" style="text-align:right;font-family:var(--f-num)" aria-label="Amount ${k+1}"></td><td><input data-f="c${k}" value="${esc(x.cc)}" placeholder="optional" aria-label="Cost centre ${k+1}"></td></tr>`).join("");
    const p=dlg("Split this row",`<p>${dmy(r.txn_date)} · ${esc(r.narr)} · <b>${inr(tot)}</b></p><p>Give each ledger its share. Put the division in <b>Cost centre</b> if the ledger has cost centres in Tally. The lines must add up to the row amount.</p>
      <table class="plain" style="width:100%"><thead><tr><th>Ledger</th><th>Amount</th><th>Cost centre (division)</th></tr></thead><tbody>${rowsH}</tbody></table>
      <div class="acts" style="margin-top:8px"><button class="btn" type="button" id="spAdd">Add a line</button><span id="spLeft" style="font-family:var(--f-num)"></span></div>
      <label style="display:flex;gap:8px;align-items:center;margin-top:8px"><input type="checkbox" data-f="rule" value="" id="spRule" style="width:auto"> Save as a split rule for this counterparty</label>${ledgerList()}`,
      [["Cancel",null],...(cur.lines.length?[["Remove the split","clear"]]:[]),["Save split","save",1]]);
    const box=[...document.querySelectorAll(".dlg")].pop();const left=()=>{let u=0;box.querySelectorAll('[data-f^="a"]').forEach(i=>{u+=Math.round((parseFloat(i.value.replace(/,/g,""))||0)*100);});const d=tot-u;box.querySelector("#spLeft").textContent=d?`Left to split: ${inr(d)}`:"Lines add up";box.querySelector("#spLeft").style.color=d?"var(--diff)":"var(--ok)";};
    box.addEventListener("input",left);left();box.querySelector("#spRule").onchange=e=>{e.target.value=e.target.checked?"1":"";};
    box.querySelector("#spAdd").onclick=()=>{const t=box.querySelector("tbody"),k=t.rows.length;t.insertAdjacentHTML("beforeend",`<tr><td><input data-f="l${k}" list="ledl"></td><td><input data-f="a${k}" inputmode="decimal" style="text-align:right;font-family:var(--f-num)"></td><td><input data-f="c${k}" placeholder="optional"></td></tr>`);};
    const x=await p;if(!x)return;
    if(x.v==="clear"){if(await run(()=>api("/api/bank/split/clear",{id:r.id}),"Split removed"))done();return;}
    L=[];for(let k=0;("l"+k) in x.form;k++)L.push({ledger:x.form["l"+k],amount:x.form["a"+k],cc:x.form["c"+k]});
    try{const res=await api("/api/bank/split",{id:r.id,lines:L,rule:x.form.rule==="1"});toast(`Split saved${res.rule?`; rule saved and applied to ${res.applied} row(s)`:""}${res.proposed?`; ${res.proposed} split proposal(s) in L2`:""}`);done();return;}catch(e){toast(e.message,1);}
  }
}
```

**How it works, part by part:**
1. `const cur=await api("/api/bank/split?id="+r.id);const tot=(r.debit||r.credit);` — fetches saved lines; the row amount is whichever of debit or credit is not zero.
2. `let L=cur.lines.length?cur.lines.map(x=>({…})):[{…},{…}];` — start from the saved lines (amounts converted from paise to rupee text with `(x.amount/100).toFixed(2)`), else two empty lines. The `({ … })` brackets let an arrow function return an object.
3. `for(;;){ … }` — an endless loop. It leaves only through a `return`. It repeats when the server refuses the save, so the dialog reopens with what the user typed.
4. `L.map((x,k)=>`<tr>…`).join("")` — builds one table row per line. `k` is the row number, used in `data-f="l${k}"`, `"a${k}"`, `"c${k}"`. `list="ledl"` links the input to the `<datalist id="ledl">` of ledger names (`ledgerList()`).
5. `const p=dlg("Split this row",…,[["Cancel",null],...(cur.lines.length?[["Remove the split","clear"]]:[]),["Save split","save",1]]);` — the dialog's Promise is kept in `p` (not awaited yet) so the code below can wire the live elements first. `...( cond ? [...] : [] )` is spread: add the Remove button only when a split exists.
6. `const box=[...document.querySelectorAll(".dlg")].pop();` — `querySelectorAll` returns a list-like object; `[...list]` makes a real array; `.pop()` takes the last one, the newest dialog.
7. `const left=()=>{…}` — adds up all amount boxes (`[data-f^="a"]`: attribute starts with `a`) in paise using `Math.round(parseFloat(...)*100)` and shows `tot-u` as "Left to split" in amber, or "Lines add up" in green.
8. `box.addEventListener("input",left);left();` — recalculate on every keystroke inside the dialog, and once now.
9. `spAdd` click — `insertAdjacentHTML("beforeend", …)` adds another input row at the end of the `tbody`.
10. `const x=await p;if(!x)return;` — now wait for the user. `if(x.v==="clear")…` removes the split.
11. `for(let k=0;("l"+k) in x.form;k++)L.push({…})` — the `in` test checks whether the key `l0`, `l1` … exists, so the loop collects as many lines as were in the dialog.
12. `await api("/api/bank/split",{id:r.id,lines:L,rule:x.form.rule==="1"})` — saves. The toast text uses nested template literals to mention a saved rule and split proposals. `catch(e){toast(e.message,1);}` shows the server's refusal (for example "lines do not add up") and the loop starts again.

**To change it safely:**
- The amount check on the server is the real guard; the "Left to split" line is only a help.
- `done` is a callback from B1 that refreshes the screen. Keep calling it after each successful save.

### prototype/ui/index.html: MENU and NAME (lines 370–380)

**Purpose:** `// the list of screens, grouped for the left rail, and a code-to-name lookup`

**Flow:**
```
MENU = [ [group title, letter, [ [code, name], … ]], … ]
   │
   ├──► rail() draws it
   ├──► palette() searches it (Ctrl+K)
   └──► NAME = { "P3": "GSTR-2B reconciliation", … }  used by head() and go()
```

**Code (verbatim, lines 372–382 of ui/index.html):**
```javascript
const MENU=[
 ["Client data","C",[["C1","Clients"],["C2","Import inbox"],["C3","Ledger map"]]],
 ["Posting","P",[["P1","Sales"],["P2","Purchases"],["P3","GSTR-2B reconciliation"],["P4","GSTR-1 & 3B working"],["P5","Rate-wise ledger map"]]],
 ["Bank entries","B",[["B1","Bank statement"],["B2","Suspense groups"],["B3","Statement checks"],["B4","Bank formats"]]],
 ["Queries","Q",[["Q1","Query register"]]],
 ["Learning rules","L",[["L1","Rules"],["L2","Proposals"],["L3","Rule library"],["L4","Learner health"],["L5","Global rules"],["L6","Agent chains"]]],
 ["Settings","S",[["S1","GST portal"],["S2","Tally connection"],["S3","Zoho connection"],["S4","AI corner"],["S5","Sign-off & backups"]]],
 ["Reports","R",[["R1","GSTR-1 working"],["R2","GSTR-3B working"],["R3","2B reconciliation"],["R4","Bank by ledger"],["R5","Query register"],["R6","Import register"],["R7","Posting register"],["R8","Completeness"],["R9","Audit trail"],["R10","Receipts & Payments"],["R11","GSTR-1 tables & JSON"],["R12","3B set-off & tie"],["R13","ITC schedule & letters"],["R14","Bank auditor flags"],["R15","Bank reconciliation"]]],
 ["Help","H",[["H1","How to use VoucherFlow"]]],
];
const NAME={};MENU.forEach(m=>m[2].forEach(([r,n])=>NAME[r]=n));
```

> Beta 1.5: a new menu item, L6 Agent chains.

**How it works, part by part:**
1. `const MENU=[ … ];` — an array of arrays. Each group is `["Client data","C",[["C1","Clients"],…]]`: a title, a one-letter tag, and a list of `[code, name]` pairs. It is data, not code, so adding a menu item is one more pair.
2. The reference codes follow the letter: C client data, P posting, B bank, Q queries, L learning rules, S settings, R reports, H help.
3. `const NAME={};MENU.forEach(m=>m[2].forEach(([r,n])=>NAME[r]=n));` — an empty object, then two nested loops. `m[2]` is the third item of a group (its list of pairs). `([r,n])` destructures each pair into `r` (code) and `n` (name). `NAME[r]=n` stores it. After this, `NAME.P3` is `"GSTR-2B reconciliation"`.

**To change it safely:**
- A menu entry needs a matching `SCREENS.<code>` function. `go()` silently ignores a code with no screen.
- The report codes R1–R15 are also listed in the loop at line 1353; keep both lists in step.

### prototype/ui/index.html: rail (lines 381–390)

**Purpose:** `// draw the left menu with count badges, and open a screen on click or Enter`

**Flow:**
```
S.counts ──► for each MENU group: heading ──► for each item: badge? ──► row <div class="ri" data-go="CODE">
click / Enter on a row ──► closest(".ri") ──► go(row.dataset.go)
```

**Code (verbatim, lines 383–392 of ui/index.html):**
```javascript
function rail(){
  const c=S.counts||{};const hot={P3:1,B2:1,Q1:1,L2:1,R8:1,R13:1,R14:1};
  $("#rail").innerHTML=MENU.map(([h,l,items])=>`<h6><span>${l}</span>${esc(h)}</h6>`+items.map(([r,n])=>{
    let badge="";if(r==="S4")badge=`<span class="n ${S.meta&&S.meta.ai_mode!=="off"?"st-on":"st-off"}">${S.meta?({off:"Off",local:"Local",cloud:"On"}[S.meta.ai_mode]||"Off"):""}</span>`;
    else if(c[r]!==undefined&&c[r]>0)badge=`<span class="n${hot[r]?" hot":""}">${c[r]}</span>`;
    else badge=`<span class="n"></span>`;
    return `<div class="ri${r===CUR?" on":""}" data-go="${r}" tabindex="0" role="link"><span class="ref">${r}</span><span>${esc(n)}</span>${badge}</div>`;}).join("")).join("");
}
$("#rail").addEventListener("click",e=>{const it=e.target.closest(".ri");if(it)go(it.dataset.go);});
$("#rail").addEventListener("keydown",e=>{if(e.key==="Enter"){const it=e.target.closest(".ri");if(it)go(it.dataset.go);}});
```

**How it works, part by part:**
1. `const c=S.counts||{};` — the server's count of open items per screen, or an empty object before the first load.
2. `const hot={P3:1,B2:1,…}` — screens whose badge turns red. An object used as a set: `hot[r]` is truthy for listed codes.
3. `$("#rail").innerHTML=MENU.map(([h,l,items])=>`<h6>…`+items.map(([r,n])=>{…}).join("")).join("");` — an outer `map` over groups and an inner `map` over items. Each returns an HTML string; `join("")` glues them into the rail's content.
4. `if(r==="S4")badge=…` — the AI corner shows its mode (Off, Local, On) instead of a number. The inner lookup `({off:"Off",local:"Local",cloud:"On"}[S.meta.ai_mode]||"Off")` is an object used as a switch.
5. `else if(c[r]!==undefined&&c[r]>0)badge=…` — a count badge only when the count is above zero.
6. `` `<div class="ri${r===CUR?" on":""}" data-go="${r}" tabindex="0" role="link">…` `` — the current screen gets the extra class `on`. `tabindex="0"` makes the div reachable with the Tab key; `role="link"` tells screen readers it acts as a link.
7. Lines 389–390 — one `click` listener and one `keydown` listener on the whole rail, not one per row. `e.target.closest(".ri")` finds the row that was hit, even when the click landed on the inner `<span>`. This is called event delegation.

**To change it safely:**
- Badges come from `S.counts`, produced by `/api/state` in Rust. A new badge needs the count added there.
- Keep `data-go` and the class `ri`; both listeners and the CSS depend on them.

### prototype/ui/index.html: refresh and chrome (lines 391–398)

**Purpose:** `// reload server state, then repaint the menu, top-bar pills and status bar`

**Flow:**
```
refresh() ──► GET /api/state ──► S ──► rail() ──► chrome()
chrome():  client name ──► #wsBtn   AI mode ──► #pAI   audit chain ──► #pChain
           Tally status (CTX.tally) ──► #pTally   user / file / data folder / version ──► #status
```

**Code (verbatim, lines 393–400 of ui/index.html):**
```javascript
async function refresh(){S=await api("/api/state");rail();chrome();}
function chrome(){
  const m=S.meta;$("#wsBtn").innerHTML=m?`<b>${esc(m.client_name)}</b> · FY ${esc(m.fy)}`:"No client open";
  const ai=m?m.ai_mode:"off";$("#pAI").innerHTML=ai==="off"?'<i class="off"></i>AI · off':ai==="local"?"<i></i>AI · local":"<i></i>AI · masked";
  $("#pChain").innerHTML=S.chain?(S.chain.ok?`<i></i>Audit chain · ${S.chain.entries}`:'<i style="background:var(--open)"></i>Audit chain broken'):'<i class="off"></i>Audit chain';
  const t=CTX.tally;$("#pTally").innerHTML=t===undefined?'<i class="off"></i>Tally · not checked':t?`<i></i>Tally · ${esc(t)}`:'<i style="background:var(--open)"></i>Tally · offline';
  $("#status").innerHTML=`<span>User <b>${esc(S.user)}</b></span><span>Workspace <b>${esc(S.file||"none")}</b></span><span>Data folder <b>${esc(S.client_dir||S.data_dir)}</b></span>${S.counts&&S.counts.unknown?`<span style="color:var(--open)">${S.counts.unknown} posting(s) with unknown result: resolve in R7</span>`:""}<span class="grow"></span><span>VoucherFlow ${esc(S.version.replace("-beta.1"," beta 1"))}</span>`;
}
```

**How it works, part by part:**
1. `async function refresh(){S=await api("/api/state");rail();chrome();}` — the standard "something changed on the server" call. Most button handlers end with `await refresh();go("X");`.
2. `const m=S.meta;` — `meta` is the open client's settings; it is `undefined` when no client is open.
3. `m?`<b>${esc(m.client_name)}</b> · FY ${esc(m.fy)}`:"No client open"` — a ternary choosing between two strings.
4. The AI pill: three states in a chain of ternaries: `ai==="off"?…:ai==="local"?…:…`. The green or grey dot is the `<i>` element; the class `off` makes it grey.
5. The chain pill: `S.chain.ok` shows the entry count; otherwise a red "Audit chain broken". The chain is a list of hashed log entries, so a change made outside the program breaks it.
6. `const t=CTX.tally;` — `undefined` means "not checked yet", a text means connected, a falsy value means offline. Three states from one variable.
7. `$("#status").innerHTML=…` — the bottom bar: user, workspace file, data folder, an unknown-posting warning when `S.counts.unknown` is above zero, a spacer (`class="grow"`), and the version. `S.version.replace("-beta.1"," beta 1")` rewrites the version text for display.

**To change it safely:**
- `chrome()` reads `S`, so call `refresh()` (not `chrome()` alone) after a server change.
- The `esc()` calls matter here too: the client name comes from a file the user imported.

### prototype/ui/index.html: go (lines 399–404)

**Purpose:** `// open a screen by its code, falling back to Clients when no client is open`

**Flow:**
```
go("B1") ──► known screen? ──no──► stop
                 │yes
                 ▼
    no client open and screen not in {C1,S1,S3,H1}? ──yes──► CUR = "C1"
                 │no                                          │
                 ▼                                            ▼
              CUR = ref ──► rail() ──► clear #view ──► await SCREENS[CUR](view)
                                                          │throws
                                                          ▼
                                             error box with the message
```

**Code (verbatim, lines 401–406 of ui/index.html):**
```javascript
async function go(ref){
  if(!SCREENS[ref])return;
  if(!S.meta&&!["C1","S1","S3","H1"].includes(ref)){CUR="C1";}else CUR=ref;
  rail();const v=$("#view");v.className="main";v.innerHTML="";
  try{await SCREENS[CUR](v);}catch(e){v.className="main page";v.innerHTML=head(CUR,NAME[CUR],"")+`<div class="pagebody"><div class="msg err">${esc(e.message)}</div></div>`;}
}
```

**How it works, part by part:**
1. `if(!SCREENS[ref])return;` — `SCREENS` is an object whose keys are screen codes. An unknown key gives `undefined`, so nothing happens.
2. `if(!S.meta&&!["C1","S1","S3","H1"].includes(ref)){CUR="C1";}else CUR=ref;` — without an open client only the four screens that do not need one may open; anything else goes to Clients.
3. `rail();` — repaint the menu so the new row is highlighted.
4. `const v=$("#view");v.className="main";v.innerHTML="";` — empty the main area and reset its class (screens that are plain pages set `main page`).
5. `await SCREENS[CUR](v);` — `SCREENS[CUR]` looks up the function by name, then `(v)` calls it with the main element. This is a dynamic call: the code in brackets decides which function runs.
6. `catch(e){…head(CUR,NAME[CUR],"")+…esc(e.message)…}` — any error in a screen (including a failed `api()`) is shown in a red box inside a normal header, so the app never goes blank.

**To change it safely:**
- Every redraw in the app is `go(ref)`. Screens re-call `go` after saving so they re-read the server.
- Add a code to the allowed list at line 401 only if the screen works with no client open.

### prototype/ui/index.html: head and why (lines 405–410)

**Purpose:** `// the title block shared by every screen, and the small grey hint text`

**Flow:**
```
head(ref,title,sub,extra) ──► [stamp ref] [title + sub] [Prepared by user · date · client name · GSTIN]
why(text) ──► <span class="why">escaped text</span>
```

**Code (verbatim, lines 407–412 of ui/index.html):**
```javascript
function head(ref,title,sub,extra){
  const m=S.meta||{};
  return `<div class="head"><span class="stamp">${ref}</span><div class="title"><h1>${esc(title)}</h1><p>${sub||""}</p></div>
  <div class="sign">${extra||""}Prepared by <b>${esc(S.user)}</b> · ${new Date().toLocaleDateString("en-GB")}<br>${m.client_name?`${esc(m.client_name)} · ${esc(m.client_gstin||"GSTIN not set")}`:"No client open"}</div></div>`;
}
const why=t=>`<span class="why">${esc(t)}</span>`;
```

**How it works, part by part:**
1. `const m=S.meta||{};` — use an empty object when no client is open, so `m.client_name` is `undefined` instead of an error.
2. `<span class="stamp">${ref}</span>` — the screen code in a box, matching the rail. `ref` is trusted here (it is one of our codes).
3. `<p>${sub||""}</p>` — the sub-title is **not** escaped: callers pass sentences and sometimes markup, and escape any data themselves (for example `esc(S.meta.tol_days)` in P3).
4. `${extra||""}Prepared by <b>${esc(S.user)}</b> · ${new Date().toLocaleDateString("en-GB")}` — `en-GB` gives day/month/year. This block is printed on exports as the working-paper sign-off.
5. `${m.client_name?`…`:"No client open"}` — a template inside a template, chosen by a ternary.
6. `const why=t=>`<span class="why">${esc(t)}</span>`;` — a one-line arrow function returning HTML.

**To change it safely:**
- Because `sub` is raw HTML, never pass user data to it without `esc()`.

### prototype/ui/index.html: Grid, part 1: setup and column list (lines 413–419)

**Purpose:** `// create one grid object: its HTML shell, its state and its column list`

**Flow:**
```
Grid(host, options) ──► new id "g1","g2"… ──► write filter box + empty <table> into host
                    ──► find el / table / style / note ──► cols = [tick-box column?] + options.cols
                    ──► g = { rows, checked, sel, o, shown }   (state kept in one object)
```

**Code (verbatim, lines 415–421 of ui/index.html):**
```javascript
let GID=0;
function Grid(host,o){
  const id="g"+(++GID);const g={rows:[],checked:new Set(),sel:null,o};
  host.innerHTML=`<div class="gridwrap"><div class="gfilt"><input type="search" placeholder="Filter: words, >5000, <500, =1180 (all must match)" aria-label="Filter rows"><span></span></div><div class="grid" id="${id}" tabindex="0"><table><colgroup></colgroup><thead><tr></tr></thead><tbody></tbody></table></div><div class="fitnote"></div><style></style></div>`;
  const el=host.querySelector(".grid"),tbl=el.querySelector("table"),st=host.querySelector("style"),note=host.querySelector(".fitnote");
  const cols=(o.multi?[{k:"_c",h:'<input type="checkbox" aria-label="Select all shown">',min:32,ideal:32,frz:"L",cls:"sel",v:r=>`<input type="checkbox" ${g.checked.has(r[o.key])?"checked":""} aria-label="Select row">`}]:[]).concat(o.cols);
  g.shown=cols;
```

**How it works, part by part:**
1. `let GID=0;` — a counter so that two grids on one page never share an id.
2. `function Grid(host,o)` — a factory: call it as `Grid(element, options)` and it returns the object `g`. `o` is the options object: `key` (the unique field of a row), `cols`, `multi` (tick boxes), `onSelect`, `onCheck`, `onFilter`, `totals`, `note`, `fkey`, `amount`.
3. `const id="g"+(++GID);` — `++GID` adds one first, then gives the value. The id is used in the CSS that freezes columns.
4. `const g={rows:[],checked:new Set(),sel:null,o};` — the grid's state: rows now shown, a `Set` of ticked row keys, the selected key, and the options (short-hand `o` means `o:o`).
5. `host.innerHTML=`…`` — one template builds the whole shell: the filter box (`.gfilt`), the `.grid` div (focusable via `tabindex="0"` for the arrow keys), an empty `table` with `colgroup`, `thead`, `tbody`, a note line, and an empty `<style>` for generated CSS.
6. `const el=…,tbl=…,st=…,note=…;` — one `const` can declare several names separated by commas. Each uses `querySelector` to hold an element for later.
7. `const cols=(o.multi?[{k:"_c",…}]:[]).concat(o.cols);` — if `multi` is on, put a tick-box column first, else nothing, then `concat` the caller's columns. A column is an object, for example `{k:"doc_date",h:"Date",min:86,ideal:86,frz:"L",cls:"mono",v:r=>dmy(r.doc_date)}`. Its keys: `k` field name; `h` header; `min` smallest width in px; `ideal` preferred width; `flex` share of spare space; `frz` `"L"` or `"R"` to freeze; `prio` drop order when narrow (low drops first); `grp` columns that drop together; `num` right-align; `money` a function that returns paise to total; `v` a function that returns the cell HTML; `cls`, `tdc`, `title` styling and tooltip.
8. `g.shown=cols;` — the columns currently visible. `layout()` changes it.

**To change it safely:**
- Every grid screen (P1, P2, P3, B1, Q1) passes columns in this shape. Add a new key to the column objects only together with its use in `layout` or `paint`.

### prototype/ui/index.html: Grid, part 2: g.layout, fitting columns to the width (lines 420–438)

**Purpose:** `// choose which columns fit, give them widths, and freeze the left and right columns`

**Flow:**
```
avail = width of grid ──► all columns' min widths too wide?
      ──yes──► drop columns by prio (lowest first; a grp goes together) until they fit
      ──► widths = min, then grow toward ideal with spare space, then share what is left by flex
      ──► write <col> widths, <th> headers, sticky-position CSS for frozen columns, the note line
      ──► g.paint()
```

**Code (verbatim, lines 422–440 of ui/index.html):**
```javascript
  g.layout=()=>{
    const avail=el.clientWidth;if(!avail)return;
    let use=cols.slice();const sum=a=>a.reduce((s,c)=>s+c.min,0);const dropped=[];
    for(const c of cols.filter(c=>c.prio&&c.prio<9).sort((a,b)=>a.prio-b.prio)){if(sum(use)<=avail)break;if(!use.includes(c))continue;const grp=c.grp?cols.filter(x=>x.grp===c.grp):[c];use=use.filter(x=>!grp.includes(x));dropped.push(c.grp||c.h);}
    const w=new Map(use.map(c=>[c,c.min]));let spare=avail-sum(use);
    for(const c of use){if(spare<=0)break;const a=Math.min((c.ideal||c.min)-c.min,spare);w.set(c,c.min+a);spare-=a;}
    const fx=use.filter(c=>c.flex),fs=fx.reduce((s,c)=>s+c.flex,0);if(spare>0&&fs)fx.forEach(c=>w.set(c,w.get(c)+Math.floor(spare*c.flex/fs)));
    g.shown=use;g.w=w;
    tbl.querySelector("colgroup").innerHTML=use.map(c=>`<col style="width:${w.get(c)}px">`).join("");
    tbl.style.width=[...w.values()].reduce((a,b)=>a+b,0)+"px";
    tbl.querySelector("thead tr").innerHTML=use.map(c=>`<th class="${c.num?"num ":""}${c.cls||""}" title="${esc(c.tip||"")}">${c.h}</th>`).join("");
    let css="",left=0;const lastL=use.map(c=>c.frz).lastIndexOf("L");
    use.forEach((c,j)=>{if(c.frz==="L"){css+=`#${id} tr>:nth-child(${j+1}){position:sticky;left:${left}px;z-index:2}#${id} thead tr>:nth-child(${j+1}){z-index:4}#${id} tr.tot>:nth-child(${j+1}){z-index:5}`;if(j===lastL)css+=`#${id} tr>:nth-child(${j+1}){box-shadow:inset -1px 0 var(--line)}#${id}.sx tr>:nth-child(${j+1}){box-shadow:inset -1px 0 var(--line),6px 0 8px -6px rgba(38,19,31,.25)}`;left+=w.get(c);}
      if(c.frz==="R"){css+=`#${id} tr>:nth-child(${j+1}){position:sticky;right:0;z-index:2;box-shadow:inset 1px 0 var(--line)}#${id} thead tr>:nth-child(${j+1}){z-index:4}#${id} tr.tot>:nth-child(${j+1}){z-index:5}#${id}.ex tr>:nth-child(${j+1}){box-shadow:inset 1px 0 var(--line),-6px 0 8px -6px rgba(38,19,31,.25)}`;}});
    st.textContent=css;
    const over=sum(use)>avail;const fz=use.filter(c=>c.frz==="L"&&c.k!=="_c").map(c=>c.h||"row").join(", "),fr=use.filter(c=>c.frz==="R").map(c=>c.h).join(", ");
    note.innerHTML=`<span>Columns fitted to <b>${avail}px</b></span>`+(dropped.length?`<span>Moved to the evidence panel: <b>${dropped.map(esc).join(", ")}</b></span>`:"<span>All columns shown</span>")+`<span>Frozen: <b>${esc(fz)}</b> left${fr?` · <b>${esc(fr)}</b> right`:""}</span>`+(over?"<span>Scroll sideways for the rest; frozen columns stay</span>":"")+(o.note?`<span>${o.note}</span>`:"");
    g.paint();
  };
```

**How it works, part by part:**
1. `const avail=el.clientWidth;if(!avail)return;` — the pixel width of the grid. If the grid is hidden, stop.
2. `let use=cols.slice();` — a copy of the column list that we may shorten. `const sum=a=>a.reduce((s,c)=>s+c.min,0);` — adds the `min` of every column: `reduce` folds a list into one number, starting at 0.
3. `for(const c of cols.filter(c=>c.prio&&c.prio<9).sort((a,b)=>a.prio-b.prio)){…}` — only columns with a `prio` may be dropped; `sort` puts the lowest `prio` first. The loop stops (`break`) as soon as the rest fits.
4. `const grp=c.grp?cols.filter(x=>x.grp===c.grp):[c];use=use.filter(x=>!grp.includes(x));` — drop the column, or its whole group (IGST, CGST and SGST go together). `dropped.push(c.grp||c.h)` remembers the name for the note.
5. `const w=new Map(use.map(c=>[c,c.min]));let spare=avail-sum(use);` — a `Map` from column to width, all at minimum, and how many pixels are left.
6. `const a=Math.min((c.ideal||c.min)-c.min,spare);` — grow each column toward its `ideal`, never more than the spare. Next, `fx`/`fs` share what is still left among `flex` columns in proportion to their `flex` number (Narration has `flex:3`).
7. `tbl.querySelector("colgroup").innerHTML=…<col style="width:…px">` and `tbl.style.width=…` — set explicit widths, so the table does not stretch by itself.
8. `thead tr` — the header cells, with a tooltip from `c.tip`.
9. `css+=`#${id} tr>:nth-child(${j+1}){position:sticky;left:${left}px;z-index:2}`…` — for each column marked `frz:"L"`, write a CSS rule: the nth cell of every row becomes `position:sticky` at the running `left` offset, so it stays in view while the rest scrolls. `"R"` does the same with `right:0`. `box-shadow` draws the divider. The result goes in the grid's own `<style>` element (`st.textContent=css`). This is how frozen panes are done without a spreadsheet library.
10. `note.innerHTML=…` — builds the line under the grid: the width, which columns moved to the evidence panel, which are frozen. `g.paint();` ends the function.

**To change it safely:**
- The `min` widths of frozen columns add up quickly. If their sum exceeds the grid width the grid scrolls sideways.
- Dropped columns are shown by each screen's `onSelect` through `g.hidden(key)` (see P1, B1).

### prototype/ui/index.html: Grid, part 3: g.paint and totals (lines 439–450)

**Purpose:** `// draw the rows and the totals line, and keep the select-all box in step`

**Flow:**
```
g.rows ──► for each row: each shown column ──► c.v(row) or esc(row[c.k]) ──► <td>
       ──► add money columns into sums ──► totals row ("Shown N", money sums, last balance)
       ──► write <tbody> ──► header tick box state + click ──► edges() shadows
```

**Code (verbatim, lines 441–452 of ui/index.html):**
```javascript
  g.paint=()=>{
    const use=g.shown;const sums={};
    const body=g.rows.map((r,i)=>{use.forEach(c=>{if(c.money)sums[c.k]=(sums[c.k]||0)+(Number(c.money(r))||0);});
      return `<tr data-i="${i}" class="${r[o.key]===g.sel?"sel":""}${g.checked.has(r[o.key])?" chk":""}">${use.map(c=>`<td class="${c.num?"num ":""}${c.cls||""}${c.tdc?" "+c.tdc(r):""}"${c.title?` title="${esc(c.title(r))}"`:""}>${c.v?c.v(r,i):esc(r[c.k])}</td>`).join("")}</tr>`;}).join("");
    const tot=o.totals===false?"":`<tr class="tot">${use.map((c,j)=>{if(c.money)return `<td class="num">${inr(c.balance?(g.rows.length?c.money(g.rows[g.rows.length-1]):0):sums[c.k]||0)}</td>`;
      if(j===use.findIndex(x=>!x.money&&x.k!=="_c"&&x.frz!=="L")||(c.frz==="L"&&c.k!=="_c"&&j===use.map(x=>x.frz).lastIndexOf("L")))return j===use.map(x=>x.frz).lastIndexOf("L")?`<td>Shown ${g.rows.length}</td>`:`<td data-lab>${g.checked.size?`Selected ${g.checked.size}`:""}</td>`;return "<td></td>";}).join("")}</tr>`;
    tbl.querySelector("tbody").innerHTML=body+(g.rows.length?tot:"");
    const hc=tbl.querySelector("thead input");if(hc){hc.checked=g.rows.length>0&&g.rows.every(r=>g.checked.has(r[o.key]));hc.onclick=e=>{g.rows.forEach(r=>e.target.checked?g.checked.add(r[o.key]):g.checked.delete(r[o.key]));g.paint();o.onCheck&&o.onCheck();};}
    edges();
  };
  const edges=()=>{el.classList.toggle("sx",el.scrollLeft>0);el.classList.toggle("ex",el.scrollLeft+el.clientWidth<el.scrollWidth-1);};
  el.addEventListener("scroll",edges);
```

**How it works, part by part:**
1. `const sums={};` and `if(c.money)sums[c.k]=(sums[c.k]||0)+(Number(c.money(r))||0);` — for each money column keep a running total. `Number(...)||0` turns a missing or non-numeric value into 0.
2. `` `<tr data-i="${i}" class="…">…</tr>` `` — one row per record. `data-i` is the row's position in `g.rows`, used later to find the record from a click. The classes `sel` and `chk` mark selected and ticked rows.
3. `c.v?c.v(r,i):esc(r[c.k])` — if the column has a cell function `v`, use it (it returns ready HTML); otherwise show the escaped field value.
4. `${c.tdc?" "+c.tdc(r):""}` and `title="…"` — optional per-row class and tooltip, for example the green or red tick in `tkCol`.
5. `const tot=o.totals===false?"":…` — the totals row can be switched off (the query register does). For a money column it shows `inr(sum)`; for a column marked `balance:1` it shows the last row's value instead of a sum. The first text cell shows `Shown N` or `Selected N`.
6. `tbl.querySelector("tbody").innerHTML=body+(g.rows.length?tot:"");` — put everything into the table in one assignment, which is fast.
7. `const hc=tbl.querySelector("thead input");if(hc){hc.checked=…every(…);hc.onclick=e=>{…};}` — the header tick box is checked when all shown rows are ticked; clicking it ticks or unticks all shown rows (add or delete from the `Set`), repaints and calls `o.onCheck`.
8. `const edges=()=>{el.classList.toggle("sx",…);el.classList.toggle("ex",…);};` — `classList.toggle(name, condition)` adds or removes a class. `sx` shows a shadow on the frozen left edge when scrolled right; `ex` does the same on the right. Line 450 runs it on every `scroll` event.

**To change it safely:**
- Cell HTML from a `v:` function is inserted as it is, so every `v` function must call `esc()` for data it prints.
- The totals logic is a dense one-liner; test with a grid that has frozen columns, a balance column and no money column.

### prototype/ui/index.html: Grid, part 4: selection, clicks and keyboard (lines 451–458)

**Purpose:** `// select a row on click, tick with the box or the space bar, move with the arrow keys`

**Flow:**
```
click on row ──► tick box? ──yes──► add/remove key in g.checked ──► o.onCheck()
                     │no
                     ▼
               g.select(key) ──► highlight row ──► o.onSelect(row)   (fills the evidence drawer)
↓ / ↑ ──► move selection, scroll it into view      Space ──► tick or untick the selected row
```

**Code (verbatim, lines 453–460 of ui/index.html):**
```javascript
  g.select=(key)=>{g.sel=key;el.querySelectorAll("tbody tr").forEach(t=>t.classList.toggle("sel",!!(g.rows[+t.dataset.i]&&g.rows[+t.dataset.i][o.key]===key)));const r=g.rows.find(x=>x[o.key]===key);if(r&&o.onSelect)o.onSelect(r);};
  el.addEventListener("click",e=>{const tr=e.target.closest("tr[data-i]");if(!tr)return;const r=g.rows[+tr.dataset.i];
    if(e.target.matches('input[type=checkbox]')){e.target.checked?g.checked.add(r[o.key]):g.checked.delete(r[o.key]);tr.classList.toggle("chk",e.target.checked);o.onCheck&&o.onCheck();g.foot();return;}
    g.select(r[o.key]);});
  el.addEventListener("keydown",e=>{const i=g.rows.findIndex(r=>r[o.key]===g.sel);
    if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();const n=Math.max(0,Math.min(g.rows.length-1,i+(e.key==="ArrowDown"?1:-1)));if(g.rows[n]){g.select(g.rows[n][o.key]);const tr=el.querySelector(`tr[data-i="${n}"]`);tr&&tr.scrollIntoView({block:"nearest"});}}
    if(e.key===" "&&o.multi&&i>=0){e.preventDefault();const k=g.rows[i][o.key];g.checked.has(k)?g.checked.delete(k):g.checked.add(k);const tr=el.querySelector(`tr[data-i="${i}"]`);if(tr){tr.classList.toggle("chk",g.checked.has(k));const cb=tr.querySelector("td.sel input");if(cb)cb.checked=g.checked.has(k);}g.foot();o.onCheck&&o.onCheck();}});
  g.foot=()=>{const hc=tbl.querySelector("thead input");if(hc)hc.checked=g.rows.length>0&&g.rows.every(r=>g.checked.has(r[o.key]));const lab=tbl.querySelector("tr.tot td[data-lab]");if(lab)lab.textContent=g.checked.size?`Selected ${g.checked.size}`:"";};
```

**How it works, part by part:**
1. `g.select=(key)=>{g.sel=key;…}` — remember the key, then toggle the `sel` class on every row by comparing `g.rows[+t.dataset.i][o.key]` with `key`. The `+` in front of a string turns it into a number. Then find the record and call `o.onSelect(r)` so the screen can fill its drawer.
2. `el.addEventListener("click",e=>{const tr=e.target.closest("tr[data-i]");if(!tr)return;…})` — one click handler for the whole table. `closest` climbs from the clicked cell to its row. A click outside a data row (header, totals) ends here.
3. `if(e.target.matches('input[type=checkbox]')){…return;}` — if the click hit a tick box, update the `Set` and the row class, call `o.onCheck`, then `g.foot()`, and return before selecting.
4. `el.addEventListener("keydown",…)` — the grid has `tabindex="0"`, so it can get the keyboard. `ArrowDown/ArrowUp` computes the new index with `Math.max(0,Math.min(g.rows.length-1,i+…))` (clamped to the list), selects it and calls `scrollIntoView({block:"nearest"})`. `e.preventDefault()` stops the page scrolling.
5. `if(e.key===" "&&o.multi&&i>=0)` — Space ticks the selected row. `g.checked.has(k)?g.checked.delete(k):g.checked.add(k);` is an If written as a ternary used as a statement.
6. `g.foot=()=>{…}` — refresh the select-all box and the "Selected N" label without repainting the whole table.

**To change it safely:**
- Screens read ticked rows with `[...g.checked]` and the selected row through `onSelect`. Keep the `Set` of keys (`o.key`, usually `id`) as the one source of truth.

### prototype/ui/index.html: Grid, part 5: the filter box (lines 459–468)

**Purpose:** `// filter the rows as the user types: words must all match, >5000 <500 =1180 compare amounts`

**Flow:**
```
type in the filter box ──► wait 180 ms of silence ──► g.q = text, remembered in CTX["q_"+screen]
        ──► g.set(g.all):
              for each row: every term must match
                 term like >5000 / <500 / =1180 ? ──► compare the row's amount in paise
                 else ──► any field of the row contains the word (case-blind)
              ──► "N of M rows match" ──► re-fit ──► keep or move the selection
```

**Code (verbatim, lines 461–470 of ui/index.html):**
```javascript
  const fin=host.querySelector(".gfilt input"),fnote=host.querySelector(".gfilt span");g.all=[];g.q=CTX["q_"+(o.fkey||CUR)]||"";fin.value=g.q;
  const amt=r=>Number(o.amount?o.amount(r):(Number(r.debit||0)+Number(r.credit||0))||r.total||r.amount||0);
  g.match=r=>g.q.trim().split(/\s+/).filter(Boolean).every(t=>{const m=t.match(/^([<>=])([\d.,]+)$/);if(m){const x=Math.round(parseFloat(m[2].replace(/,/g,""))*100),a=amt(r);return m[1]===">"?a>x:m[1]==="<"?a<x:a===x;}t=t.toLowerCase();return Object.values(r).some(v=>v!==null&&typeof v!=="object"&&String(v).toLowerCase().includes(t));});
  g.words=()=>g.q.trim().split(/\s+/).filter(t=>t&&!/^[<>=][\d.,]+$/.test(t)).join(" ");
  g.set=(rows)=>{g.all=rows;rows=g.q.trim()?rows.filter(g.match):rows;fnote.textContent=g.q.trim()?`${rows.length} of ${g.all.length} rows match`:"";g.rows=rows;const keys=new Set(rows.map(r=>r[o.key]));[...g.checked].forEach(k=>{if(!keys.has(k))g.checked.delete(k);});g.layout();if(g.sel!==null&&keys.has(g.sel))g.select(g.sel);else if(rows.length)g.select(rows[0][o.key]);else o.onSelect&&o.onSelect(null);};
  g.hidden=k=>!g.shown.some(c=>c.k===k);
  let ft=0;fin.oninput=()=>{clearTimeout(ft);ft=setTimeout(()=>{g.q=fin.value;CTX["q_"+(o.fkey||CUR)]=g.q;g.set(g.all);o.onFilter&&o.onFilter();},180);};
  new ResizeObserver(()=>g.layout()).observe(el);
  return g;
}
```

**How it works, part by part:**
1. `const fin=…,fnote=…;g.all=[];g.q=CTX["q_"+(o.fkey||CUR)]||"";fin.value=g.q;` — `fin` is the input, `fnote` the small text beside it. The filter text lives in `CTX`, keyed by screen (`q_B1`), so it survives a redraw. The palette also writes this key to open a screen with a filter set (line 1384).
2. `const amt=r=>Number(o.amount?o.amount(r):(Number(r.debit||0)+Number(r.credit||0))||r.total||r.amount||0);` — the amount of a row in paise: from a custom function, else debit plus credit, else `total`, else `amount`.
3. `g.match=r=>g.q.trim().split(/\s+/).filter(Boolean).every(t=>{…})` — split the text on spaces (`/\s+/` is any run of white space), drop empty pieces, and require **every** term to match (so "gokul 4200" narrows).
4. `const m=t.match(/^([<>=])([\d.,]+)$/);` — a term that is `<`, `>` or `=` followed by a number. The number is converted with `Math.round(parseFloat(m[2].replace(/,/g,""))*100)` to paise so it compares with the stored amount. `m[1]===">"?a>x:m[1]==="<"?a<x:a===x` is a chained ternary for the three operators.
5. `Object.values(r).some(v=>v!==null&&typeof v!=="object"&&String(v).toLowerCase().includes(t))` — any plain field of the row contains the word. `some` stops at the first hit.
6. `g.words=()=>…` — returns only the word terms (no `>5000` terms). `ruleFromFilter` uses it as the rule keyword.
7. `g.set=(rows)=>{…}` — the entry point every screen calls with its rows. It keeps the full list in `g.all`, filters, writes "N of M rows match", drops ticks for rows that disappeared, calls `g.layout()` (which paints), and keeps or resets the selection.
8. `g.hidden=k=>!g.shown.some(c=>c.k===k);` — true when column `k` was dropped for width. Screens use it to show that field in the drawer instead.
9. `let ft=0;fin.oninput=()=>{clearTimeout(ft);ft=setTimeout(()=>{…},180);};` — a debounce: each keystroke cancels the previous timer, so filtering runs 180 ms after typing stops. It calls `o.onFilter` if given.
10. `new ResizeObserver(()=>g.layout()).observe(el);return g;` — a `ResizeObserver` calls a function whenever an element changes size, so a resized window re-fits the columns. The function returns `g`.

**To change it safely:**
- The filter is client-side and works on whatever the screen gave to `g.set`. A field that is an object is skipped on purpose.
- Ctrl+F (line 1393) focuses this box when it has text. The "Rule from filter" button (B1) uses `g.words()` and `g.rows`.

### prototype/ui/index.html: workLayout, tabsHtml, wireTabs (lines 469–476)

**Purpose:** `// the frame of a grid screen: command bar, tab strip, grid and a side drawer for evidence`

**Flow:**
```
workLayout(v,ref,title,sub,cmd,tabs) ──► head ─ .cmd (buttons) ─ .strip (tabs) ─ .work [ #gh grid | #drawer ]
window narrow (<1100px) and user has not chosen ──► hide drawer, button says "Show evidence"
tabsHtml(list,cur) ──► buttons with counts       wireTabs(v,cb) ──► one click listener ──► cb(tab key)
```

**Code (verbatim, lines 471–478 of ui/index.html):**
```javascript
function workLayout(v,ref,title,sub,cmd,tabs){
  v.innerHTML=head(ref,title,sub)+`<div class="cmd">${cmd}</div><div class="strip" role="tablist">${tabs||""}</div><div class="work" id="work"><div class="gridwrap" id="gh"></div><aside class="drawer" id="drawer" aria-label="Evidence"></aside></div>`;
  // Narrow window: the grid keeps its essential columns and the evidence panel folds away until asked for.
  const w=v.querySelector("#work"),auto=()=>{if(CTX.drawer===undefined){const fold=w.clientWidth<1100;w.classList.toggle("nodrawer",fold);const b=v.querySelector("#drw");if(b)b.textContent=fold?"Show evidence ⟨":"Hide evidence ⟩";}};
  new ResizeObserver(auto).observe(w);setTimeout(auto);
}
function tabsHtml(list,cur){return list.map(([k,l,n,flag])=>`<button role="tab" data-tab="${k}" aria-selected="${k===cur}"${flag?' class="flag"':""}>${esc(l)}<b>${n}</b></button>`).join("");}
function wireTabs(v,cb){v.querySelector(".strip").addEventListener("click",e=>{const b=e.target.closest("button[data-tab]");if(b)cb(b.dataset.tab);});}
```

**How it works, part by part:**
1. `v.innerHTML=head(…)+`<div class="cmd">${cmd}</div>…`` — the screen passes its button row (`cmd`) and tab buttons (`tabs`) as ready HTML strings. The frame adds an empty `#gh` for the grid and an `aside#drawer` for evidence.
2. `const w=…,auto=()=>{if(CTX.drawer===undefined){…}};` — `auto` hides the drawer when the work area is under 1100 px wide, but only while the user has not pressed the Hide/Show button (that button sets `CTX.drawer`). `w.classList.toggle("nodrawer",fold)` flips the class that the CSS uses to remove the drawer column.
3. `new ResizeObserver(auto).observe(w);setTimeout(auto);` — run `auto` on every resize, and once after the page has been built (`setTimeout` with no delay means "next turn").
4. `tabsHtml(list,cur)` — each tab is `[key,label,count,flag]`. `aria-selected="${k===cur}"` writes `true` or `false`, which the CSS reads to underline the tab. `flag` adds the class `flag`, which colours the count red (used for Suspense and Blocked).
5. `wireTabs(v,cb)` — one listener on the strip; `e.target.closest("button[data-tab]")` finds the tab; `cb(b.dataset.tab)` tells the screen which tab was chosen. Each screen then updates `aria-selected` and calls `g.set(filt(tab))`.

**To change it safely:**
- The ids `gh`, `drawer`, `work`, `drw` are used by every grid screen. The Hide/Show button (`#drw`) is created by the screen, not by this function.

### prototype/ui/index.html: TK, tkCol and DONE (lines 477–479)

**Purpose:** `// one table of posting statuses: symbol, colour class and explanation`

**Flow:**
```
row.status ("posted","rejected",…) ──► TK[status] = [symbol, css class, tooltip]
tkCol: shows symbol in the tick column, class on the cell, tooltip on hover
DONE(status) ──► true for posted / exported / confirmed_posted
```

**Code (verbatim, lines 479–484 of ui/index.html):**
```javascript
const TK={posted:["✓","ok","Posted to Tally"],confirmed_posted:["✓","ok","Confirmed in Tally after an unknown result"],exported:["⇢","e","Exported to a file; not confirmed in Tally"],rejected:["✕","x","Tally rejected it"],blocked:["✕","x","Stopped by the checker"],unknown:["?","q","No clear answer from Tally"],confirmed_not_posted:["·","n","Confirmed not in Tally"],imported:["·","n","Not posted yet"]};
/* Status dots: green done, orange pending or in progress, red not done because it failed or cannot go (Suspense). */
const DOT={posted:"g",confirmed_posted:"g",exported:"o",unknown:"o",imported:"o",rejected:"r",blocked:"r",confirmed_not_posted:"r"};
function dot(c,t){return `<span class="dot ${c}" title="${esc(t||"")}"></span>`;}
const tkCol={k:"tk",h:"●",min:28,ideal:28,frz:"L",cls:"tk",title:r=>(TK[r.status]||TK.imported)[2]+(r.ledger==="Suspense"&&!DONE(r.status)?" · ledger is Suspense":""),v:r=>dot(r.ledger==="Suspense"&&!DONE(r.status)?"r":DOT[r.status]||"o",(TK[r.status]||TK.imported)[2])};
const DONE=s=>["posted","exported","confirmed_posted"].includes(s);
```

> Beta 1.5: the tick column shows a red, orange or green dot (`dot`). Red means failed or still in Suspense. Orange means pending. Green means done.

**How it works, part by part:**
1. `const TK={posted:["✓","ok","Posted to Tally"],…};` — an object used as a lookup table. Each value is an array of three: symbol, CSS class (`ok`, `x`, `e`, `q`, `n`), and tooltip text.
2. `(TK[r.status]||TK.imported)` — look up the status; an unknown status falls back to `imported`. `[0]`, `[1]`, `[2]` pick the three parts, used by `v`, `tdc` and `title` of `tkCol`.
3. `const tkCol={k:"tk",h:"✓",min:28,…,frz:"L",…}` — a ready-made grid column, shared by P1, P2 and B1 (and the bank columns). It is frozen on the left.
4. `const DONE=s=>[…].includes(s);` — `includes` tests membership. "Done" means posted, exported to a file, or confirmed in Tally after an unknown answer. Tabs and edit boxes use it: a finished record cannot be edited.

**To change it safely:**
- A new status from Rust needs a new row in `TK`, or it shows as "Not posted yet". Also decide whether it counts as `DONE`.

### prototype/ui/index.html: postFlow (lines 482–496)

**Purpose:** `// confirm, post or export the selected records, and show what happened`

**Flow:**
```
postFlow(table, ids, target, rows, after)
   no rows ticked? ──► toast "Select rows first"
   ──► confirm dialog (count, value, where it goes) ──cancel──► stop
   ──► POST /api/post {table, ids, target}
   ──► result dialog: counts · masters created first · per-record status · XML file buttons
         if Tally was down: an XML file was written instead ──► "Save XML file" / "Open outbox"
   ──► refresh() ──► after()  (the screen reloads itself)
```

**Code (verbatim, lines 487–501 of ui/index.html):**
```javascript
async function postFlow(table,ids,target,rows,after){
  if(!ids.length){toast("Select rows first",1);return;}
  const tot=rows.filter(r=>ids.includes(r.id)).reduce((s,r)=>s+(table==="doc"?Number(r.total):Number(r.debit)+Number(r.credit)),0);
  const m=S.meta;const where=target==="tally"?`TallyPrime company <b>${esc(m.tally_company||m.client_name)}</b> at <b>${esc(m.tally_host)}:${esc(m.tally_port)}</b>`:target==="xml"?"a Tally import XML file in the outbox":"a Zoho Books journal file in the outbox";
  const ok=await dlg(target==="tally"?"Post to Tally":"Export",`<p>${ids.length} voucher(s), value <b style="font-family:var(--f-num)">${inr(tot)}</b>, to ${where}.</p><p>Each voucher is checked first (debits equal credits, GST heads, date inside FY ${esc(m.fy)}, ledgers). A voucher already posted is not sent again. Every attempt is written to the posting register (R7) with Tally's answer.</p>`,[["Cancel",null],[target==="tally"?"Post":"Export","go",1]]);
  if(!ok)return;
  const r=await run(()=>api("/api/post",{table,ids,target}));if(!r)return;
  const sm=r.summary||{};
  const lines=r.results.map(x=>`<tr><td>#${x.id}</td><td><span class="chip ${x.status==="posted"?"ok":x.status==="exported"||x.status==="duplicate"?"diff":"open"}">${esc(x.status)}</span></td><td>${esc(x.message)}</td></tr>`).join("");
  const ms=(r.masters||[]);const mH=ms.length?`<h5>Masters first</h5><p>${ms.length} ledger master(s) were needed before the vouchers.</p><table class="plain"><thead><tr><th>Ledger</th><th>Group</th><th>Why</th><th>Status</th></tr></thead><tbody>${ms.map(m=>`<tr><td>${esc(m.name)}</td><td>${esc(target==="zoho"?m.zoho_type:m.group)}</td><td>${esc(m.basis)}</td><td><span class="chip ${m.status==="created"?"ok":m.status==="failed"?"open":"diff"}">${esc(m.status)}</span></td></tr>`).join("")}</tbody></table>`:"";
  const off=r.tally_down?`<div class="msg warn">TallyPrime did not answer. VoucherFlow wrote an import file instead${ms.length?", with the missing masters first":""}. In TallyPrime: Gateway of Tally &gt; Import &gt; Transactions, and select the file.</div>`:"";
  const btns=r.file?[["Save XML file","dl"],["Open outbox","ob"],["Close","c",1]]:[["Open outbox","ob"],["Close","c",1]];
  await dlg("Result",`${off}<div class="split">${Object.entries(sm).map(([k,n])=>`<div><span>${esc(k)}</span><b>${n}</b></div>`).join("")}</div>${sm.exported?`<p>Files are in <span style="font-family:var(--f-num)">${esc(r.outbox)}</span>${r.file?` (latest: <b>${esc(r.file)}</b>)`:""}. Import them in TallyPrime (Import &gt; Transactions), then the posting register keeps the file hash.</p>`:""}${mH}<table class="plain"><thead><tr><th>Record</th><th>Status</th><th>Detail</th></tr></thead><tbody>${lines}</tbody></table>`,btns).then(x=>{if(x&&x.v==="ob")api("/api/open_outbox",{}).then(o=>toast("Outbox: "+o.path));if(x&&x.v==="dl")dlPath(`/api/outbox/file?name=${encodeURIComponent(r.file)}`,"XML saved to your Downloads folder. Import it in TallyPrime.");});
  await refresh();after&&after();
}
```

**How it works, part by part:**
1. `async function postFlow(table,ids,target,rows,after)` — `table` is `"doc"` (sales/purchases) or `"bank"`; `ids` the ticked keys; `target` is `"tally"`, `"xml"` or `"zoho"`; `rows` the screen's rows (for the value); `after` a function to run last.
2. `const tot=rows.filter(r=>ids.includes(r.id)).reduce((s,r)=>s+(table==="doc"?Number(r.total):Number(r.debit)+Number(r.credit)),0);` — total value of the ticked rows in paise: `filter` keeps ticked rows, `reduce` adds invoice totals or debit plus credit.
3. `const where=target==="tally"?…:target==="xml"?…:…;` — the sentence that says where the vouchers go, chosen by a chained ternary.
4. `const ok=await dlg("Post to Tally",…,[["Cancel",null],[…,"go",1]]);if(!ok)return;` — a confirm step. The text promises the checks the server does: debits equal credits, GST heads, date inside the year, ledgers.
5. `const r=await run(()=>api("/api/post",{table,ids,target}));if(!r)return;` — `{table,ids,target}` is shorthand for `{table:table,ids:ids,target:target}`. `run()` shows any error as a toast and returns `null`.
6. `r.results.map(x=>`<tr>…`).join("")` — one row per record with a coloured chip (`ok`, `diff`, `open`) chosen from `x.status`.
7. `const ms=(r.masters||[]);const mH=ms.length?`…Masters first…`:"";` — the server creates missing ledger masters **before** the vouchers; this table shows them (group for Tally, `zoho_type` for Zoho). This is the "masters first, then entries" rule visible to the user.
8. `const off=r.tally_down?`…`:"";` — when Tally did not answer, the server wrote an import file; the message tells the user how to load it (Gateway of Tally, Import, Transactions).
9. `await dlg("Result",…,btns).then(x=>{…})` — the result dialog. `Object.entries(sm).map(([k,n])=>…)` turns the summary object into small count boxes. `.then(x=>…)` handles the buttons after the dialog closes: `ob` opens the outbox folder through the server, `dl` downloads the XML file via `dlPath` (line 1325).
10. `await refresh();after&&after();` — reload the counts, then call the screen's own reload function if given.

**To change it safely:**
- `after` is the screen's `reload` (P1, P2, B1). If you add a caller, pass a function that redraws the screen.
- The result fields (`results`, `summary`, `masters`, `tally_down`, `file`, `outbox`) come from `/api/post` in Rust.

### prototype/ui/index.html: checkPanel (lines 497–502)

**Purpose:** `// show the voucher that would be posted and the checks it passes or fails`

**Flow:**
```
checkPanel(table,id) ──► POST /api/check ──► { legs, errors, warnings, idem }
   ──► legs table (ledger, Dr, Cr, totals)
   ──► list: ✕ errors (red), ! warnings (amber), ✓ "Debits equal credits…" when clean
   ──► idempotency key (first 32 characters)
   returns an HTML string for the drawer
```

**Code (verbatim, lines 502–507 of ui/index.html):**
```javascript
async function checkPanel(table,id){
  const c=await api("/api/check",{table,id}).catch(e=>({errors:[e.message],warnings:[]}));
  let legs="";if(c.legs){let dr=0,cr=0;legs=`<table class="legs">${c.legs.map(l=>{if(l.dr>0)dr+=l.dr;else cr-=l.dr;return `<tr><td>${esc(l.ledger)}</td><td class="num">${l.dr>0?inr(l.dr):""}</td><td class="num">${l.dr<0?inr(-l.dr):""}</td></tr>`;}).join("")}<tr class="t"><td>Total</td><td class="num">${inr(dr)}</td><td class="num">${inr(cr)}</td></tr></table>`;}
  const chk=(c.errors||[]).map(e=>`<li><span class="t" style="color:var(--open)">✕</span>${esc(e)}</li>`).join("")+(c.warnings||[]).map(e=>`<li><span class="t" style="color:var(--diff)">!</span>${esc(e)}</li>`).join("")+(c.legs&&!(c.errors||[]).length?`<li><span class="t" style="color:var(--ok)">✓</span>Debits equal credits; GST heads, FY and ledgers pass</li>`:"");
  return `<h5>Voucher that will be posted</h5>${legs||'<div class="box">No voucher: fix the checks below.</div>'}<h5>Checks</h5><ul class="chk">${chk}</ul>${c.idem?`<h5>Idempotency key</h5><div class="src">${esc(c.idem.slice(0,32))}…</div>`:""}`;
}
```

**How it works, part by part:**
1. `await api("/api/check",{table,id}).catch(e=>({errors:[e.message],warnings:[]}))` — `.catch` on a Promise supplies a fallback value; here a failed call becomes a one-error answer, so the panel never throws.
2. `let dr=0,cr=0;` and `c.legs.map(l=>{if(l.dr>0)dr+=l.dr;else cr-=l.dr;…})` — each leg has a signed `dr` value: positive is debit, negative is credit. The two running totals are for the Total line. `+=` and `-=` change a variable in place.
3. `const chk=(c.errors||[]).map(…)+(c.warnings||[]).map(…)+(c.legs&&!(c.errors||[]).length?…:"")` — three strings added: errors, warnings, and the green tick only when there are legs and no errors.
4. `c.idem?…esc(c.idem.slice(0,32))…` — the idempotency key is a fingerprint the server uses so the same voucher is never posted twice. Only the start is shown.
5. The function **returns** a string; the caller puts it in the drawer: `$("#ck").innerHTML=await checkPanel("doc",r.id);`.

**To change it safely:**
- It runs each time a row is selected, so keep it fast. B1 skips it for Suspense rows because they cannot be posted.

### prototype/ui/index.html: ledger suggestion listener (lines 503–508)

**Purpose:** `// when the user types in any ledger box, ask the server for matching ledger names`

**Flow:**
```
any input in the page ──► is it <input list="ledl">? ──no──► ignore
   ──► text under 2 characters? ──► ignore
   ──► wait 220 ms ──► GET /api/coa/suggest?q=…&ctx=…&limit=10
   ──► rebuild <datalist id="ledl">: suggestions (with group and source) first, then known ledgers not already listed
```

**Code (verbatim, lines 508–513 of ui/index.html):**
```javascript
let SUGT=0;
document.addEventListener("input",e=>{const el=e.target;if(!el.matches||!el.matches('input[list="ledl"]'))return;clearTimeout(SUGT);const q=el.value.trim();if(q.length<2)return;
  SUGT=setTimeout(async()=>{const r=await api(`/api/coa/suggest?q=${encodeURIComponent(q)}&ctx=${encodeURIComponent(el.dataset.ctx||"")}&limit=10`).catch(()=>null);const dl=document.getElementById("ledl");if(!r||!dl)return;
   const seen=new Set(r.map(x=>x.name.toUpperCase()));dl.innerHTML=r.map(x=>`<option value="${esc(x.name)}" label="${esc((x.group||"")+" · "+x.source)}">`).join("")+(CTX.ledgers||[]).filter(n=>!seen.has(n.toUpperCase())).map(n=>`<option value="${esc(n)}">`).join("");},220);});
function ledgerList(){return `<datalist id="ledl">${(CTX.ledgers||[]).map(n=>`<option value="${esc(n)}">`).join("")}</datalist>`;}
async function loadLedgers(){const r=await api("/api/ledgers").catch(()=>null);if(!r)return;const s=new Set();((r.tally&&r.tally.names)||[]).forEach(n=>s.add(n));(r.used||[]).forEach(u=>u.name&&s.add(u.name));CTX.ledgers=[...s].sort();}
```

**How it works, part by part:**
1. `document.addEventListener("input",e=>{…})` — one listener on the **whole document**, so every ledger box on every screen, present or future, is covered. This is event delegation again.
2. `const el=e.target;if(!el.matches||!el.matches('input[list="ledl"]'))return;` — `matches(css)` tests an element against a selector. Only inputs linked to the list `ledl` continue.
3. `clearTimeout(SUGT);` … `SUGT=setTimeout(async()=>{…},220);` — a debounce so a request is sent once typing pauses. `SUGT` is a global holding the timer number.
4. `` `/api/coa/suggest?q=${encodeURIComponent(q)}&ctx=${encodeURIComponent(el.dataset.ctx||"")}&limit=10` `` — `encodeURIComponent` makes text safe inside an address. `data-ctx` on the input (for example `bank_dr` or `sales`) tells the server what kind of ledger is wanted; the server ranks the chart-of-accounts library accordingly.
5. `.catch(()=>null)` and `if(!r||!dl)return;` — a failed call or a missing list quietly does nothing.
6. `const seen=new Set(r.map(x=>x.name.toUpperCase()));` — names already suggested, in capitals, to avoid repeats.
7. `<option value="…" label="${esc((x.group||"")+" · "+x.source)}">` — the browser's dropdown shows the group and where the suggestion came from (the learner, the Tally list, the default library). The value inserted is only the name.
8. `ledgerList()` — builds the starting `<datalist>` from `CTX.ledgers`. `loadLedgers()` fills `CTX.ledgers` from `/api/ledgers`: the Tally list plus ledgers already used, as a sorted `Set`. Screens that have ledger inputs append `ledgerList()` to their HTML.

**To change it safely:**
- Add `list="ledl"` to any new input to get suggestions; add `data-ctx` if the server should rank by context.
- Only one `<datalist id="ledl">` may exist on a page, because the listener finds it by `getElementById`.

### prototype/ui/index.html: SCREENS.C1, Clients (lines 513–529)

**Purpose:** `// list the client workspaces, and create, open, restore or load the demo of one`

**Flow:**
```
GO C1 ──► S.clients ──► cards (one per .vfw file) ──► click / Enter ──► POST client/open ──► refresh ──► loadLedgers ──► go P1
      ──► form: name, GSTIN, FY ──► "Create workspace" ──► POST client/create ──► go C2
      ──► "Workspace from another PC": recovery key + .vfw file ──► POST workspace/bring ──► go C1
      ──► "Load demo workspace" ──► POST demo ──► go P1
(the after("C1",…) add-on at line 887 adds the folder boxes and the data-folder section)
```

**Code (verbatim, lines 518–536 of ui/index.html):**
```javascript
SCREENS.C1=async v=>{
  v.className="main page";
  const cards=(S.clients||[]).map(c=>`<div class="card${c.file===S.file?" on":""}" data-file="${esc(c.file)}" tabindex="0"><h4>${esc(c.name||c.file)}</h4><p>${esc(c.gstin||"GSTIN not set")} · FY ${esc(c.fy)}</p><p>${esc(c.file)} · ${esc(c.modified)}</p></div>`).join("");
  v.innerHTML=head("C1","Clients","One workspace file (.vfw) per client and year, kept on this PC")+`<div class="pagebody">
  <section class="sec"><div><h2>Open a client</h2><div class="lead">Click a workspace to open it. Every open is recorded in the audit trail.</div></div><div>${cards?`<div class="cards">${cards}</div>`:`<div class="empty"><h3>No client workspaces yet</h3>Create one on the right, or load the demo workspace to see every screen with sample data.</div>`}</div></section>
  <section class="sec"><div><h2>New client</h2><div class="lead">The GSTIN's first two digits set the home state, which decides IGST versus CGST and SGST checks.</div></div>
   <div class="form"><div class="f"><label>Client name</label><input id="nName" placeholder="Legal name"></div><div class="f"><label>GSTIN</label><input id="nG" placeholder="15 characters" maxlength="15" style="text-transform:uppercase"></div>
   <div class="f"><label>Financial year</label><select id="nFy"><option>2026-27</option><option>2025-26</option><option>2027-28</option></select></div><div class="f" style="align-self:end"><button class="btn pri" id="nGo">Create workspace</button></div></div></section>
  <section class="sec"><div><h2>Workspace from another PC</h2><div class="lead">Each PC keeps its own workspace key. Type the recovery key of the PC that made the file (S5 on that PC). VoucherFlow encrypts the copy with this PC's key.</div></div><div class="form"><div class="f full"><label>Recovery key</label><input id="bKey" autocomplete="off" placeholder="XXXXXXXX-XXXXXXXX-… (64 characters)"></div><div class="f"><input type="file" id="bFile" accept=".vfw" hidden><button class="btn" id="bGo">Choose the .vfw file…</button></div></div></section>
  <section class="sec"><div><h2>Erase a client</h2><div class="lead">DPDP Act erasure: removes the client's workspace, folders, backups on this PC and its patterns in the firm store. It cannot be undone. Books may have to be kept for a period set by law; check that first.</div></div><div class="form"><div class="f"><label>Client</label><select id="eF">${(S.clients||[]).map(c=>`<option value="${esc(c.file)}">${esc(c.name||c.file)} · ${esc(c.fy||"")}</option>`).join("")}</select></div><div class="f" style="align-self:end"><button class="btn" id="eGo"${(S.clients||[]).length?"":" disabled"}>Erase…</button></div></div></section>
  <section class="sec"><div><h2>Demo workspace</h2><div class="lead">Fictional textile mill, April 2026: sales and purchase registers, a GSTR-2B JSON and a bank statement, imported through the same path as real files.</div></div><div><button class="btn" id="demo">Load demo workspace</button></div></section>
  </div>`;
  v.querySelectorAll(".card").forEach(c=>{const open=async()=>{if(await run(()=>api("/api/client/open",{file:c.dataset.file}),"Workspace opened")){await refresh();await loadLedgers();go("P1");}};c.onclick=open;c.onkeydown=e=>{if(e.key==="Enter")open();};});
  $("#nGo").onclick=async()=>{if(await run(()=>api("/api/client/create",{name:$("#nName").value,gstin:$("#nG").value,fy:$("#nFy").value}),"Workspace created")){await refresh();go("C2");}};
  $("#eGo").onclick=()=>eraseClient($("#eF").value);
  $("#demo").onclick=async()=>{if(await run(()=>api("/api/demo",{}),"Demo workspace loaded")){await refresh();await loadLedgers();go("P1");}};
  $("#bGo").onclick=()=>$("#bFile").click();
  $("#bFile").onchange=async e=>{const f=e.target.files[0];if(!f)return;const r=await run(async()=>{const res=await fetch(`/api/workspace/bring?name=${encodeURIComponent(f.name)}&key=${encodeURIComponent($("#bKey").value)}&t=${TOKEN}`,{method:"POST",body:await f.arrayBuffer(),headers:{"X-VF-Token":TOKEN}});const j=await res.json();if(!res.ok||j.error)throw new Error(j.error||res.statusText);return j;},r=>r.file+" is now in the clients list");if(r){await refresh();go("C1");}};
};
```

> Beta 1.5: S1 has the GSTIN names section, and C1 has the Erase a client section with the button `eGo`.

**How it works, part by part:**
1. `SCREENS.C1=async v=>{…}` — a screen is an async function that receives the main element `v`. It is stored in the `SCREENS` object under its code.
2. `v.className="main page";` — a plain page layout (no grid and drawer), unlike the grid screens that keep `main`.
3. `(S.clients||[]).map(c=>`<div class="card${c.file===S.file?" on":""}" data-file="${esc(c.file)}" tabindex="0">…`).join("")` — one card per workspace file. The open one gets the class `on`. `data-file` carries the file name for the click handler.
4. `cards?`<div class="cards">${cards}</div>`:`<div class="empty">…`` — a ternary inside a template: cards, or an empty-state message. Strings are truthy when not empty.
5. The big template (lines 516–524) is four `<section class="sec">` blocks: each has a left column with `<h2>` and `class="lead"` text and a right column with the controls. `class="form"` and `class="f"` are CSS layout helpers. `id="nName"`, `nG`, `nFy`, `nGo` are the ids the handlers find.
6. `v.querySelectorAll(".card").forEach(c=>{const open=async()=>{…};c.onclick=open;c.onkeydown=e=>{if(e.key==="Enter")open();};});` — wire every card. `open` is defined once per card (a closure that remembers `c`).
7. `if(await run(()=>api("/api/client/open",{file:c.dataset.file}),"Workspace opened")){await refresh();await loadLedgers();go("P1");}` — the standard sequence: call, refresh state, refresh ledger names, open the next screen.
8. `$("#nGo").onclick=async()=>{…}` — read the three inputs with `$("#nName").value` and so on and send them. A later `after("C1",…)` replaces this handler (line 888) to add the folder.
9. `$("#bFile").onchange=async e=>{…}` — the file picker. `e.target.files[0]` is the chosen file. The call uses `fetch` directly because the body is the file's raw bytes: `await f.arrayBuffer()`. It adds the recovery key and the file name to the address with `encodeURIComponent`. A manual check `if(!res.ok||j.error)throw new Error(…)` mimics `api()`.

**To change it safely:**
- Because of `after("C1",…)`, the ids `nFy`, `nGo`, `.card` must stay, or the add-on fails.
- Opening a client always passes through `refresh()` then `go()`; skipping `refresh()` leaves the top bar showing the old client.

### prototype/ui/index.html: SCREENS.C2, Import inbox: the import handlers (lines 544–556)

**Purpose:** `// send each chosen or dropped file to the server and show the result, asking when it is a duplicate or swapped`

**Flow:**
```
files from [Choose files] or drag-and-drop ──► many(files): for each file ──► send(file)
send: build query (name, kind, account, force, password, bank format) ──► POST raw bytes /api/import
   duplicate? ──► ask "Same file again" ──► Import anyway ──► send again with force
   swapped debit/credit columns? ──► ask ──► Swap / Import as read ──► send again
   else ──► add a result line (batch, kind, rows, notes, skipped rows)
[Scan inbox now] ──► POST inbox/scan ──► table of files and results
```

The part of the screen above this block (lines 531–543) is one long template: a "Bring in files" section (kind, bank ledger, PDF password, bank format, drop area), an "Inbox folder" section, and a table of batches built with `b.map(x=>…)`.

**Code (verbatim, lines 567–579 of ui/index.html):**
```javascript
  const send=async(f,force,extra)=>{const q=new URLSearchParams({name:f.name,kind:$("#kind").value,account:$("#acct").value,force:force?"1":"0",...($("#pwd").value?{pwd:$("#pwd").value}:{}),...($("#pres").value?{preset:$("#pres").value}:{}),...(extra||{})});
    const buf=await f.arrayBuffer();try{const r=await api("/api/import?"+q,buf,true);
      if(r.duplicate){const ok=await dlg("Same file again",`<p>${esc(r.message)}</p>`,[["Skip",null],["Import anyway","y"]]);if(ok)return send(f,true,extra);return;}
      if(r.swapped){const ok=await dlg("Columns look swapped",`<p>${esc(r.message)}</p><p>Look at the file. Then choose how to import it.</p>`,[["Cancel",null],["Import as read","r"],["Swap and import","s",1]]);if(ok)return send(f,force,ok.v==="s"?{swap:"1"}:{as_read:"1"});return;}
      $("#impres").insertAdjacentHTML("beforeend",`<div class="msg">${esc(f.name)}: ${r.batch?`batch #${r.batch}, `:""}${esc(r.kind)}, ${r.rows} record(s).${(r.notes||[]).map(n=>" "+esc(n)+".").join("")}${r.skipped&&r.skipped.length?`<br><span style="color:var(--diff)">${r.skipped.length} row(s) skipped: ${esc(r.skipped.slice(0,5).join("; "))}${r.skipped.length>5?"…":""}</span>`:""}</div>`);}
    catch(e){$("#impres").insertAdjacentHTML("beforeend",`<div class="msg err">${esc(f.name)}: ${esc(e.message)}</div>`);}};
  api("/api/presets").then(P=>{$("#pres").insertAdjacentHTML("beforeend",P.map(p=>`<option>${esc(p.name)}</option>`).join(""));}).catch(()=>0);
  api("/api/inbox").then(r=>{$("#inb").textContent=r.folder;}).catch(()=>0);
  $("#scan").onclick=async()=>{const r=await run(()=>api("/api/inbox/scan",{}));if(!r)return;$("#scanres").innerHTML=r.files.length?`<table class="plain"><tbody>${r.files.map(x=>`<tr><td>${esc(x.file)}</td><td>${esc(x.status)}</td><td>${esc(x.message)}</td></tr>`).join("")}</tbody></table>`:'<div class="msg">No files in the inbox folder.</div>';await refresh();};
  const many=async fl=>{for(const f of fl)await send(f);await refresh();const keep=$("#impres").innerHTML;await SCREENS.C2(v);$("#impres").innerHTML=keep;};
  $("#pick").onclick=()=>$("#file").click();$("#file").onchange=e=>many([...e.target.files]);
  const d=$("#drop");d.ondragover=e=>{e.preventDefault();d.classList.add("over");};d.ondragleave=()=>d.classList.remove("over");d.ondrop=e=>{e.preventDefault();d.classList.remove("over");many([...e.dataTransfer.files]);};
};
```

**How it works, part by part:**
1. `const send=async(f,force,extra)=>{…}` — one file. `new URLSearchParams({…})` builds `name=…&kind=…` safely. The `...( cond ? {pwd:…} : {} )` pieces use spread to add the password and the bank format only when filled in. `...(extra||{})` adds `swap` or `as_read` on a retry.
2. `const buf=await f.arrayBuffer();` and `api("/api/import?"+q,buf,true)` — the third argument `true` is the `raw` flag of `api()`: the file bytes are sent unchanged and the details travel in the address.
3. `if(r.duplicate){…return send(f,true,extra);}` — the server says the file hash was already imported. The dialog offers Skip or Import anyway. `return send(...)` calls itself again with `force` set (recursion).
4. `if(r.swapped){…}` — the server saw debit and credit that look reversed (for example, all "debits" are deposits). The user chooses to import as read or swap.
5. `$("#impres").insertAdjacentHTML("beforeend",…)` — appends a result line without disturbing earlier ones. It lists the first 5 skipped rows with `r.skipped.slice(0,5).join("; ")`.
6. `catch(e){…class="msg err"…}` — a refused file shows its own red line; the next file still runs.
7. `api("/api/presets").then(P=>{…}).catch(()=>0);` — the older Promise style: `.then` runs on success, `.catch(()=>0)` swallows an error. It fills the Bank format dropdown. `/api/inbox` does the same for the inbox folder text.
8. `$("#scan").onclick=…` — scans the inbox folder on disk and lists `x.file`, `x.status`, `x.message` in a table.
9. `const many=async fl=>{for(const f of fl)await send(f);…}` — `for…of` with `await` handles files **one after another**, which keeps results in order. Then it redraws the whole screen by calling `SCREENS.C2(v)` again, and puts back the result lines it saved in `keep`.
10. `d.ondragover=e=>{e.preventDefault();d.classList.add("over");}` and `d.ondrop=…many([...e.dataTransfer.files])` — drag and drop. `preventDefault` is required to allow a drop. `[...e.dataTransfer.files]` turns the file list into an array.
11. The `<input type="file" … accept=".csv,.xls,.xlsx,.ods,.json,.txt,.pdf,.png,.jpg,.jpeg,.vfrules,.vfq" hidden>` (line 539) is clicked by the Choose button: `$("#pick").onclick=()=>$("#file").click();`. The browser shows its own file dialog.

**To change it safely:**
- A new file type needs three changes: the `accept` list, the "What is it?" options, and the Rust import router.
- The `after("C2",…)` add-on inserts a "Returns into books" section at the top of `.pagebody`; keep that class.

### prototype/ui/index.html: SCREENS.C3, Ledger map (lines 558–570)

**Purpose:** `// set the default ledgers for vouchers and show which used ledgers are missing in Tally`

**Flow:**
```
GET /api/ledgers ──► tl = set of Tally ledger names (upper-case)
   ──► form of 10 default ledgers (sales, purchase, output/input IGST, CGST, SGST, cess, round off)
   ──► table: each ledger used in this workspace + used count + yes/missing/not fetched
   ──► mastersPanel(host) adds "Books and masters" below
[Save ledgers] ──► POST settings {led_*: value}
```

**Code (verbatim, lines 581–593 of ui/index.html):**
```javascript
SCREENS.C3=async v=>{
  v.className="main page";
  const r=await api("/api/ledgers");const m=S.meta;const tl=new Set(((r.tally&&r.tally.names)||[]).map(x=>x.toUpperCase()));const has=tl.size>0;
  const keys=[["led_sales","Sales"],["led_purchase","Purchases"],["led_out_igst","Output IGST"],["led_out_cgst","Output CGST"],["led_out_sgst","Output SGST"],["led_in_igst","Input IGST"],["led_in_cgst","Input CGST"],["led_in_sgst","Input SGST"],["led_cess","Cess"],["led_roundoff","Round off"]];
  const missing=(r.used||[]).filter(u=>has&&!tl.has(String(u.name).toUpperCase()));
  v.innerHTML=head("C3","Ledger map","Default ledgers for vouchers, and which ledgers used here exist in the Tally company")+`<div class="pagebody">
  <section class="sec"><div><h2>Default ledgers</h2><div class="lead">Used when a register row names no ledger. Names must match TallyPrime exactly.</div></div><div class="form">${keys.map(([k,l])=>`<div class="f"><label>${l}</label><input data-k="${k}" value="${esc(m[k])}" list="ledl"></div>`).join("")}<div class="f"><button class="btn pri" id="saveL">Save ledgers</button></div></div></section>
  <section class="sec"><div><h2>Ledgers used in this workspace</h2><div class="lead">${has?`Compared with ${tl.size} ledgers fetched from Tally on ${esc(m.tally_ledgers_ts)}.`:"Fetch the ledger list in S2 to see which are missing in Tally. Until then the checker cannot test ledger names."}</div></div>
   <div><table class="plain"><thead><tr><th></th><th>Ledger</th><th class="num">Used</th><th>In Tally</th></tr></thead><tbody>${(r.used||[]).map(u=>{const inT=tl.has(String(u.name).toUpperCase());return `<tr><td></td><td>${esc(u.name)}</td><td class="num">${u.n}</td><td>${has?(inT?'<span class="chip ok">yes</span>':'<span class="chip open">missing</span>'):'<span class="chip">not fetched</span>'}</td></tr>`;}).join("")}</tbody></table></div></section></div>${ledgerList()}`;
  const host=document.createElement("div");host.className="pagebody";host.style.paddingTop="0";v.appendChild(host);await mastersPanel(host);
  $("#saveL").onclick=async()=>{const b={};v.querySelectorAll("[data-k]").forEach(i=>b[i.dataset.k]=i.value);if(await run(()=>api("/api/settings",b),"Ledgers saved"))refresh();};
  // missing ledgers are created by the masters plan below (or automatically before posting)
};
```

**How it works, part by part:**
1. `const tl=new Set(((r.tally&&r.tally.names)||[]).map(x=>x.toUpperCase()));const has=tl.size>0;` — builds a set of upper-case Tally names, so a lookup ignores case. `(r.tally&&r.tally.names)||[]` is the guard for "no list yet" (the file's habit instead of `?.`).
2. `const keys=[["led_sales","Sales"],…]` — a list of `[setting name, label]` pairs. The form is built from it, and `data-k="${k}"` links each input to its setting name.
3. `const missing=(r.used||[]).filter(u=>has&&!tl.has(String(u.name).toUpperCase()));` — used ledgers not in the Tally list. The variable is built but the table below recomputes per row with `tl.has(...)`.
4. `${keys.map(([k,l])=>`<div class="f"><label>${l}</label><input data-k="${k}" value="${esc(m[k])}" list="ledl"></div>`).join("")}` — `m[k]` reads the setting by its name, using square brackets with a variable. `list="ledl"` gives the ledger suggestions.
5. The table cell chooses `yes`, `missing` or `not fetched` as a coloured chip. Without a fetched list the checker cannot test ledger names, as the lead text says.
6. `const host=document.createElement("div");host.className="pagebody";host.style.paddingTop="0";v.appendChild(host);await mastersPanel(host);` — creates a container, appends it, and lets `mastersPanel` fill it, so C3 and the masters panel are separate functions.
7. `$("#saveL").onclick=async()=>{const b={};v.querySelectorAll("[data-k]").forEach(i=>b[i.dataset.k]=i.value);…api("/api/settings",b)…}` — collects every input with a `data-k` into one object and sends it.

**To change it safely:**
- A new default ledger needs: a pair in `keys`, a `led_…` setting in Rust, and use in the voucher builder.

### prototype/ui/index.html: mastersPanel, books and masters (lines 572–590)

**Purpose:** `// choose Tally or Zoho books, turn on masters-first posting, and set the group of each missing ledger`

**Flow:**
```
GET masters/plan + coa/groups (tally) + coa/groups (zoho)
   ──► books switch (Tally | Zoho)   auto-create masters On/Off   import ledger list as XML (when Tally is not answering)
   ──► plan table: ledger · in books? · group/account type (dropdown) · why this group
   change a dropdown ──► POST masters/group ──► redraw panel
   [Create N missing masters in Tally] ──► POST masters/create ──► result dialog ──► go C3
```

**Code (verbatim, lines 595–613 of ui/index.html):**
```javascript
async function mastersPanel(host){
  const m=S.meta;const P=await api("/api/masters/plan");const G=await api("/api/coa/groups?books=tally");const Z=await api("/api/coa/groups?books=zoho");
  const zo=P.books==="zoho";const miss=P.rows.filter(r=>!r.exists);
  const gsel=(r)=>zo?`<select data-z="${esc(r.name)}"><option value="">(choose)</option>${Z.groups.map(g=>`<option value="${g.value}"${g.value===r.zoho_type?" selected":""}>${esc(g.name)}</option>`).join("")}</select>`:`<select data-g="${esc(r.name)}"><option value="">(choose)</option>${G.groups.map(g=>`<option${g.value===r.group?" selected":""}>${esc(g.value)}</option>`).join("")}</select>`;
  host.innerHTML=`<section class="sec"><div><h2>Books and masters</h2><div class="lead">Suggestions and new masters follow the client's books: Tally groups for TallyPrime, account types for Zoho Books. Fetching the Tally ledger list selects Tally; a Zoho sign-in in S3 selects Zoho.</div></div>
   <div class="form"><div class="f"><label>Books</label><div class="seg" id="bk"><button data-v="tally" aria-pressed="${!zo}">TallyPrime</button><button data-v="zoho" aria-pressed="${zo}">Zoho Books</button></div></div>
   <div class="f"><label>Create missing masters before posting</label><div class="seg" id="am"><button data-v="on" aria-pressed="${m.auto_masters!=="off"}">On</button><button data-v="off" aria-pressed="${m.auto_masters==="off"}">Off</button></div><div class="hint">On: each posting first creates the ledgers it needs (parties with GSTIN and state, sales, purchase and tax ledgers), then posts the entries.</div></div>
   <div class="f full"><label>Tally does not answer? Import its ledger list as XML</label><input type="file" id="mx" accept=".xml"><div class="hint">In TallyPrime: Display More Reports &gt; List of Accounts &gt; Export (Alt+E), format XML. VoucherFlow reads ledger names and groups from the file.</div></div></div></section>
   <section class="sec" style="grid-template-columns:1fr;max-width:none"><div><h2>Masters plan</h2><div class="lead">${P.rows.length} ledger(s) are named by records not yet posted. ${P.list_size?`${miss.length} are not in ${zo?"Zoho Books":"Tally"} (${P.list_size} in the list).`:`No ${zo?"Zoho chart":"Tally ledger list"} yet: fetch it, or import the XML above.`} Set a group where VoucherFlow has none, or to correct its choice.</div></div>
   <table class="plain"><thead><tr><th>Ledger</th><th>In books</th><th>${zo?"Zoho account type":"Tally group"}</th><th>Why this group</th></tr></thead><tbody>${P.rows.map(r=>`<tr><td>${esc(r.name)}</td><td>${P.list_size?(r.exists?'<span class="chip ok">yes</span>':'<span class="chip open">missing</span>'):'<span class="chip">no list</span>'}</td><td>${r.party?esc(zo?r.zoho_name:r.group):gsel(r)}</td><td>${r.error?`<span style="color:var(--open)">${esc(r.error)}</span>`:esc(r.basis)}</td></tr>`).join("")||'<tr><td colspan="4">No records waiting.</td></tr>'}</tbody></table>
   <div class="acts" style="margin-top:10px">${!zo&&miss.length?`<button class="btn pri" id="mkm">Create ${miss.length} missing master(s) in Tally</button>`:""}</div></section>`;
  host.querySelector("#bk").onclick=async e=>{const b=e.target.closest("button");if(b&&await run(()=>api("/api/settings",{books:b.dataset.v}),"Books: "+b.textContent)){await refresh();go("C3");}};
  host.querySelector("#am").onclick=async e=>{const b=e.target.closest("button");if(b&&await run(()=>api("/api/settings",{auto_masters:b.dataset.v}),"Saved")){await refresh();go("C3");}};
  host.querySelector("#mx").onchange=async e=>{const f=e.target.files[0];if(!f)return;const r=await run(()=>api(`/api/tally/import_masters?name=${encodeURIComponent(f.name)}`,f,true),r=>`${r.n} ledgers read from the file`);if(r){await refresh();await loadLedgers();go("C3");}};
  host.querySelectorAll("[data-g],[data-z]").forEach(sel=>sel.onchange=async()=>{const name=sel.dataset.g||sel.dataset.z;const b=sel.dataset.g?{name,tally_group:sel.value}:{name,zoho_type:sel.value};if(await run(()=>api("/api/masters/group",b),"Group saved for "+name))mastersPanel(host);});
  const mk=host.querySelector("#mkm");if(mk)mk.onclick=async()=>{const r=await run(()=>api("/api/masters/create",{}));if(!r)return;
    await dlg("Masters",`<p>${esc(r.message||"")}</p><p>Sent ${r.sent}; Tally created ${r.created}.</p>${(r.masters||[]).length?`<table class="plain"><tbody>${r.masters.map(x=>`<tr><td>${esc(x.name)}</td><td>${esc(x.group)}</td><td>${esc(x.basis)}</td></tr>`).join("")}</tbody></table>`:""}${Object.keys(r.unresolved||{}).length?`<p style="color:var(--open)">Not created: ${Object.values(r.unresolved).map(esc).join("<br>")}</p>`:""}`,r.file?[["Save XML file","dl"],["Close","c",1]]:[["Close","c",1]]).then(x=>{if(x&&x.v==="dl")dlPath(`/api/outbox/file?name=${encodeURIComponent(r.file)}`);});
    await refresh();go("C3");};
}
```

**How it works, part by part:**
1. `const P=await api("/api/masters/plan");const G=await api("/api/coa/groups?books=tally");const Z=await api("/api/coa/groups?books=zoho");` — three server calls in sequence: the plan (ledgers named by unposted records), and the list of Tally groups and of Zoho account types for the dropdowns.
2. `const zo=P.books==="zoho";const miss=P.rows.filter(r=>!r.exists);` — the books in use, and the ledgers not found in them.
3. `const gsel=(r)=>zo?`<select data-z=…>`:`<select data-g=…>`` — a function that returns the right dropdown for a row. `data-z` means a Zoho account type; `data-g` a Tally group. `g.value===r.zoho_type?" selected":""` pre-selects the current choice.
4. `host.innerHTML=` the template — two sections. In the first, `class="seg"` with `aria-pressed` makes a two-button toggle; `aria-pressed="${!zo}"` writes `true` or `false`. The third field accepts an XML file (`accept=".xml"`): the "import as XML if Tally fails" route for the ledger list.
5. `r.party?esc(zo?r.zoho_name:r.group):gsel(r)` — a party ledger (customer or supplier) shows its group as text, because the server decides it from GSTIN and state; other ledgers get a dropdown.
6. `host.querySelector("#bk").onclick=async e=>{const b=e.target.closest("button");…}` — one handler for the switch; `b.dataset.v` is `tally` or `zoho`; the label comes from `b.textContent`.
7. `#mx` change handler — sends the XML file bytes to `/api/tally/import_masters`. The message `r=>`${r.n} ledgers read from the file`` is a function, so the count is shown.
8. `host.querySelectorAll("[data-g],[data-z]").forEach(sel=>sel.onchange=…)` — a CSS selector list (comma) matches both kinds of dropdown. The handler builds `{name,tally_group}` or `{name,zoho_type}` and calls `mastersPanel(host)` again to redraw.
9. `const mk=host.querySelector("#mkm");if(mk)mk.onclick=…` — the Create button exists only when masters are missing and books are Tally. It posts `/api/masters/create`, and the dialog shows what was sent and created, what could not be resolved, and an XML file to save when Tally did not answer.

**To change it safely:**
- This panel is the visible half of "create the ledger master first, then post". The automatic half is `auto_masters` and the server-side order inside `/api/post`, shown in `postFlow`'s "Masters first" table.

### prototype/ui/index.html: docScreen, SCREENS.P1 and SCREENS.P2 (lines 592–641)

**Purpose:** `// one function that makes both the Sales and the Purchases posting screens`

**Flow:**
```
docScreen("sales","P1","Sales") ──► returns a screen function
screen: GET /api/docs?kind=sales ──► counts for 4 tabs (To post · Blocked · Posted · All)
   ──► workLayout (command bar + tabs + grid + drawer) ──► Grid(columns…) ──► g.set(filter by tab)
   select a row ──► drawer: source, document, tax, Tally's answer, checks, correct party/ledger, add query
   tick rows ──► [Post to Tally] [Export Tally XML] [Export for Zoho] ──► postFlow
   [Set ledger…] ──► POST doc/set for all ticked rows
```

**Code (verbatim, lines 615–664 of ui/index.html):**
```javascript
function docScreen(kind,ref,title){
  return async v=>{
    let tab=CTX["tab"+ref]||"open";
    const rows=await api("/api/docs?kind="+kind);
    const cnt={all:rows.length,open:rows.filter(r=>!DONE(r.status)).length,stop:rows.filter(r=>["blocked","rejected","unknown"].includes(r.status)).length,done:rows.filter(r=>DONE(r.status)).length};
    const filt=t=>rows.filter(r=>t==="all"||(t==="open"&&!DONE(r.status))||(t==="stop"&&["blocked","rejected","unknown"].includes(r.status))||(t==="done"&&DONE(r.status)));
    const cmd=`<button class="btn pri" id="pT">Post to Tally</button><button class="btn" id="pX">Export Tally XML</button><button class="btn" id="pZ">Export for Zoho</button><span id="selwhy">${why("Select rows with the tick boxes")}</span><span class="vsep"></span><button class="btn" id="setL">Set ledger…</button><button class="btn" id="imp">Import ${kind==="sales"?"sales":"purchase"} file</button><button class="ghost" id="drw">Hide evidence ⟩</button>`;
    workLayout(v,ref,title,kind==="sales"?"Sales register or GSTR-1 JSON → Sales vouchers: customer Dr; sales and output GST Cr":"Purchase register → Purchase vouchers: purchase and input GST Dr; supplier Cr. 2B-only invoices arrive here from P3.",cmd,
      tabsHtml([["open","To post",cnt.open],["stop","Blocked or rejected",cnt.stop,cnt.stop>0],["done","Posted or exported",cnt.done],["all","All",cnt.all]],tab));
    const g=Grid(v.querySelector("#gh"),{key:"id",multi:true,cols:[
      {k:"src_row",h:"",min:38,ideal:38,frz:"L",cls:"rn"},tkCol,
      {k:"doc_date",h:"Date",min:86,ideal:86,frz:"L",cls:"mono",v:r=>dmy(r.doc_date)},
      {k:"doc_no",h:"Doc no",min:96,ideal:120,cls:"mono",title:r=>r.doc_no},
      {k:"party",h:kind==="sales"?"Customer":"Supplier",min:150,ideal:240,flex:3,title:r=>r.party,v:r=>r.party?esc(r.party):'<span class="susp">Party missing</span>'},
      {k:"gstin",h:"GSTIN",min:132,ideal:136,cls:"mono",prio:3},
      {k:"doc_type",h:"Type",min:46,ideal:50,prio:5},
      {k:"rate",h:"Rate",min:46,ideal:54,cls:"mono",prio:2},
      {k:"ledger",h:"Ledger",min:120,ideal:170,flex:1,cls:"ed",prio:7,title:r=>r.ledger},
      {k:"taxable",h:"Taxable",min:104,ideal:112,num:1,money:r=>r.taxable,v:r=>inr(r.taxable)},
      {k:"igst",h:"IGST",min:90,ideal:96,num:1,prio:6,grp:"IGST, CGST, SGST",money:r=>r.igst,v:r=>inr(r.igst)},
      {k:"cgst",h:"CGST",min:86,ideal:92,num:1,prio:6,grp:"IGST, CGST, SGST",money:r=>r.cgst,v:r=>inr(r.cgst)},
      {k:"sgst",h:"SGST",min:86,ideal:92,num:1,prio:6,grp:"IGST, CGST, SGST",money:r=>r.sgst,v:r=>inr(r.sgst)},
      {k:"tax",h:"Tax",min:96,ideal:104,num:1,money:r=>r.igst+r.cgst+r.sgst+r.cess,v:r=>inr(r.igst+r.cgst+r.sgst+r.cess)},
      {k:"total",h:"Invoice value",min:116,ideal:122,num:1,frz:"R",money:r=>r.total,v:r=>inr(r.total)},
    ],onCheck:()=>{const n=g.checked.size;$("#selwhy").innerHTML=n?why(n+" selected"):why("Select rows with the tick boxes");},
    onSelect:async r=>{const d=$("#drawer");if(!r){d.innerHTML='<div class="empty">Nothing here.</div>';return;}
      const extra=["gstin","doc_type","rate","ledger","igst","cgst","sgst"].filter(k=>g.hidden(k)).map(k=>`<span>${k.toUpperCase()}</span><span class="m">${["igst","cgst","sgst"].includes(k)?inr(r[k]):esc(r[k])}</span>`).join("");
      d.innerHTML=`<h5>Source</h5><div class="src">${esc(r.file_name)} · row ${r.src_row} · batch #${r.batch_id}
${esc(r.doc_no)} | ${dmy(r.doc_date)} | ${esc(r.party)} | ${inr(r.total)}</div>
      <h5>Document</h5><div class="kv"><span>Status</span><span>${esc((TK[r.status]||TK.imported)[2])}</span><span>Taxable</span><span class="m">${inr(r.taxable)}</span><span>Tax</span><span class="m">${inr(r.igst+r.cgst+r.sgst+r.cess)}</span>${extra}${r.last_post?`<span>Last attempt</span><span>${esc(r.last_post)}</span>`:""}</div>
      ${r.last_resp?`<h5>Tally's answer</h5><div class="box">${esc(r.last_resp.split(" | ")[0])}</div>`:""}
      <div id="ck"><h5>Checks</h5><div class="box">Checking…</div></div>
      ${DONE(r.status)?"":`<h5>Correct this record</h5><div class="acts"><input class="w" id="eP" value="${esc(r.party)}" list="ledl" aria-label="Party"><button class="btn" id="sP">Save party</button></div><div class="acts"><input class="w" id="eL" value="${esc(r.ledger)}" list="ledl" aria-label="Ledger"><button class="btn" id="sL">Save ledger</button></div>`}
      <h5>Query to client</h5><div class="acts"><button class="btn" id="aq">Add to query register</button></div>${ledgerList()}`;
      const sv=f=>async()=>{if(await run(()=>api("/api/doc/set",{ids:[r.id],field:f,value:$(f==="party"?"#eP":"#eL").value}),"Saved"))reload();};
      if($("#sP")){$("#sP").onclick=sv("party");$("#sL").onclick=sv("ledger");}
      $("#aq").onclick=()=>addQuery(ref,r.id,r.doc_date,r.total,`${r.party} ${r.doc_no} dated ${dmy(r.doc_date)} for ${inr(r.total)}: please `);
      $("#ck").innerHTML=await checkPanel("doc",r.id);}});
    const reload=async()=>{CTX["tab"+ref]=tab;await refresh();go(ref);};
    g.set(filt(tab));
    wireTabs(v,t=>{tab=t;CTX["tab"+ref]=t;v.querySelectorAll(".strip button").forEach(b=>b.setAttribute("aria-selected",b.dataset.tab===t));g.set(filt(t));});
    const sel=()=>[...g.checked];
    $("#pT").onclick=()=>postFlow("doc",sel(),"tally",rows,reload);$("#pX").onclick=()=>postFlow("doc",sel(),"xml",rows,reload);$("#pZ").onclick=()=>postFlow("doc",sel(),"zoho",rows,reload);
    $("#setL").onclick=async()=>{if(!g.checked.size)return toast("Select rows first",1);const x=await dlg("Set ledger",`<div class="f"><label>Ledger for ${g.checked.size} record(s)</label><input data-f="l" list="ledl" value="${esc(kind==="sales"?S.meta.led_sales:S.meta.led_purchase)}">${ledgerList()}</div>`,[["Cancel",null],["Apply","a",1]]);if(x&&await run(()=>api("/api/doc/set",{ids:sel(),field:"ledger",value:x.form.l}),r=>`${r.updated} updated`))reload();};
    $("#imp").onclick=()=>go("C2");
    $("#drw").onclick=e=>{const w=$("#work");w.classList.toggle("nodrawer");CTX.drawer=!w.classList.contains("nodrawer");e.target.textContent=w.classList.contains("nodrawer")?"Show evidence ⟨":"Hide evidence ⟩";};
  };
}
SCREENS.P1=docScreen("sales","P1","Sales");
SCREENS.P2=docScreen("purchase","P2","Purchases");
```

**How it works, part by part:**
1. `function docScreen(kind,ref,title){return async v=>{…};}` — a function that **returns** a function: a factory. `kind` (`"sales"` or `"purchase"`), `ref` and `title` are remembered by the inner function (a closure). Lines 640–641 make `SCREENS.P1` and `SCREENS.P2` from it, so both screens share every line.
2. `let tab=CTX["tab"+ref]||"open";` — the last tab used on this screen, or "open".
3. `const cnt={all:…,open:…,stop:…,done:…};` and `const filt=t=>rows.filter(…)` — counts for the tab labels, and a function that returns the rows of a tab. "stop" is blocked, rejected or unknown results.
4. `const cmd=`…`` — the command bar buttons as a string, using `kind==="sales"?"sales":"purchase"` to change a label. `why(...)` is the grey hint that shows how many rows are ticked.
5. `workLayout(v,ref,title,sub,cmd,tabsHtml([...],tab))` — builds the frame; the sub-title explains the voucher shape: for sales, customer Dr, sales and output GST Cr.
6. `Grid(v.querySelector("#gh"),{key:"id",multi:true,cols:[…]})` — the column list. See the column keys in Grid part 1. Notice the `prio` numbers (Rate 2, GSTIN 3, Type 5, IGST/CGST/SGST 6, Ledger 7). On a narrow window the column with the **lowest** number is dropped first, so Rate goes first and Ledger last. The three tax columns share `grp:"IGST, CGST, SGST"`, so they leave together.
7. `v:r=>r.party?esc(r.party):'<span class="susp">Party missing</span>'` — a cell function that flags a missing party in colour.
8. `onCheck:()=>{…}` — updates "N selected" whenever a tick changes.
9. `onSelect:async r=>{…}` — fills the drawer. `const extra=[…].filter(k=>g.hidden(k)).map(…)` shows the fields that were dropped from the grid because of width. `r.last_resp.split(" | ")[0]` takes the first part of Tally's last answer. Editing boxes appear only when `!DONE(r.status)`.
10. `const sv=f=>async()=>{…}` — a function that returns a handler (again a closure over `f`, the field name). `$("#sP").onclick=sv("party");` saves the party; `sv("ledger")` the ledger.
11. `$("#ck").innerHTML=await checkPanel("doc",r.id);` — loads the checks last, so the drawer appears at once with "Checking…".
12. `const reload=async()=>{CTX["tab"+ref]=tab;await refresh();go(ref);};` — save the tab, refresh state, redraw this screen. It is the `after` argument of `postFlow`.
13. `wireTabs(v,t=>{tab=t;…g.set(filt(t));});` — a tab click changes the rows without a server call. `setAttribute("aria-selected",…)` moves the underline.
14. `const sel=()=>[...g.checked];` and the three post buttons — the same function with a different `target` (`tally`, `xml`, `zoho`).
15. `#setL` — "Set ledger…" asks for one ledger (`data-f="l"`, defaulting to the client's sales or purchase ledger) and applies it to all ticked rows with `/api/doc/set` and `field:"ledger"`.
16. `#drw` — toggles the drawer and remembers the choice in `CTX.drawer`, which also stops the automatic folding in `workLayout`.

**To change it safely:**
- A column added to both screens goes into the one `cols` array. A field must also exist in the `/api/docs` rows.
- The 2B-only invoices that P3 adds arrive here as ordinary rows of kind `purchase`.

### prototype/ui/index.html: SCREENS.P3, GSTR-2B reconciliation, part 1: set-up and columns (lines 643–666)

**Purpose:** `// show the purchase register against GSTR-2B, bucket by bucket, in a grid`

**Flow:**
```
GET /api/recon ──► lines L with bucket (MATCHED, VALUE_DIFF, PROPOSED, AMBIGUOUS, ONLY_2B, ONLY_BOOKS, NOT_CAPTURED)
   ──► command bar [Run reconciliation] [Export R3] ──► tabs with counts
   no lines yet? ──► empty-state message + a Run button
   ──► Grid: books columns | 2B columns | pass | tax difference (frozen right)
```

**Code (verbatim, lines 666–689 of ui/index.html):**
```javascript
const BK={MATCHED:["✓","ok","Matched"],VALUE_DIFF:["Δ","d","Value difference"],PROPOSED:["?","q","Proposed match"],AMBIGUOUS:["?","q","Ambiguous"],ONLY_2B:["Δ","d","Only in 2B"],ONLY_BOOKS:["Δ","d","Only in books"],NOT_CAPTURED:["?","q","No invoice number in books"]};
SCREENS.P3=async v=>{
  let tab=CTX.tabP3||"work";
  const d=await api("/api/recon");const L=d.lines;
  const c=k=>L.filter(x=>x.bucket===k).length;
  const cmd=`<button class="btn pri" id="rr">Run reconciliation</button>${why(d.run_ts?`Last run ${d.run_ts} · books ${d.books} · 2B ${d.portal}`:`Books ${d.books} · 2B ${d.portal}`)}<span class="vsep"></span><button class="btn" id="x3">Export R3</button><button class="ghost" id="drw">Hide evidence ⟩</button>`;
  workLayout(v,"P3","GSTR-2B reconciliation","Purchase register against GSTR-2B. Strongest key first; a key shared by two rows is never guessed. Value tolerance ₹"+(Number(S.meta.tol_value)/100).toFixed(2)+", date window "+esc(S.meta.tol_days)+" days (S2).",cmd,
    tabsHtml([["work","Needs action",L.filter(x=>x.bucket!=="MATCHED"&&x.state==="open").length,1],["VALUE_DIFF","Value diff",c("VALUE_DIFF")],["PROPOSED","Proposed",c("PROPOSED")],["AMBIGUOUS","Ambiguous",c("AMBIGUOUS")],["ONLY_2B","Only in 2B",c("ONLY_2B")],["ONLY_BOOKS","Only in books",c("ONLY_BOOKS")],["NOT_CAPTURED","No inv no",c("NOT_CAPTURED")],["MATCHED","Matched",c("MATCHED")],["all","All",L.length]],tab));
  if(!L.length){$("#work").outerHTML=`<div class="empty"><h3>No reconciliation yet</h3>Import the purchase register and the GSTR-2B JSON (C2), then run the reconciliation.</div>`;$("#rr").onclick=async()=>{if(await run(()=>api("/api/recon/run",{}),r=>`${r.lines} lines`))go("P3");};return;}
  const sup=r=>r.p_party||r.b_party||"";
  const g=Grid(v.querySelector("#gh"),{key:"id",cols:[
    {k:"rn",h:"",min:38,ideal:38,frz:"L",cls:"rn",v:(r,i)=>i+1},
    {k:"tk",h:"✓",min:28,ideal:28,frz:"L",cls:"tk",tdc:r=>BK[r.bucket][1]+(r.state!=="open"?"":""),v:r=>r.state==="accepted"||r.state==="added"?"✓":BK[r.bucket][0],title:r=>BK[r.bucket][2]+(r.state!=="open"?" · "+r.state:"")},
    {k:"bucket",h:"Result",min:108,ideal:118,frz:"L",v:r=>`${esc(BK[r.bucket][2])}${r.state!=="open"?` <span class="chip">${esc(r.state)}</span>`:""}`},
    {k:"sup",h:"Supplier",min:140,ideal:220,flex:3,v:r=>esc(sup(r)),title:sup},
    {k:"gst",h:"GSTIN",min:132,ideal:136,cls:"mono",prio:3,v:r=>esc(r.p_gstin||r.b_gstin)},
    {k:"b_no",h:"Books no",min:92,ideal:110,cls:"mono"},
    {k:"b_date",h:"Books date",min:86,ideal:88,cls:"mono",prio:5,v:r=>dmy(r.b_date)},
    {k:"b_tax",h:"Books tax",min:96,ideal:104,num:1,money:r=>r.b_tax||0,v:r=>r.b_id?inr(r.b_tax):""},
    {k:"p_no",h:"2B no",min:92,ideal:110,cls:"mono",prio:7},
    {k:"p_date",h:"2B date",min:86,ideal:88,cls:"mono",prio:4,v:r=>dmy(r.p_date)},
    {k:"p_tax",h:"2B tax",min:96,ideal:104,num:1,money:r=>r.p_tax||0,v:r=>r.p_id?inr(r.p_tax):""},
    {k:"pass",h:"Pass",min:120,ideal:150,cls:"meth",prio:2},
    {k:"d_tax",h:"Tax diff",min:100,ideal:108,num:1,frz:"R",money:r=>r.d_tax,v:r=>r.d_tax?`<span style="color:var(--diff)">${inr(r.d_tax)}</span>`:"0.00"},
```

**How it works, part by part:**
1. `const BK={MATCHED:["✓","ok","Matched"],…};` — the same idea as `TK`: bucket name to symbol, class and label.
2. `let tab=CTX.tabP3||"work";` — the remembered tab. The first tab "Needs action" means "not matched and still open".
3. `const c=k=>L.filter(x=>x.bucket===k).length;` — a counter used in the tab labels.
4. `${why(d.run_ts?`Last run ${d.run_ts} · …`:`Books …`)}` — a hint line; the ternary picks between two template strings.
5. `workLayout(…,"Purchase register against GSTR-2B. Strongest key first; a key shared by two rows is never guessed. Value tolerance ₹"+(Number(S.meta.tol_value)/100).toFixed(2)+…` — the tolerance is stored in paise, so `/100` and `.toFixed(2)` (two decimals) show rupees. The matching itself runs in Rust; this screen only shows and decides.
6. `if(!L.length){$("#work").outerHTML=…;…return;}` — `outerHTML` replaces the element itself. With no lines the grid is replaced by a message, a Run button is wired, and the function ends.
7. `const sup=r=>r.p_party||r.b_party||"";` — the supplier name from whichever side has one.
8. Columns: the `✓` column uses `BK[r.bucket][1]+(r.state!=="open"?"":"")` for its class and `r.state==="accepted"||r.state==="added"?"✓":BK[r.bucket][0]` for its symbol. Books columns are `b_*`, GSTR-2B columns are `p_*`. `d_tax` is frozen right with `frz:"R"`. `money:r=>r.b_tax||0` makes the totals line add the column.
9. `v:(r,i)=>i+1` — a cell function may take the row index too; this prints a running number.

**To change it safely:**
- Bucket names are produced by the Rust reconciler. A new bucket needs an entry in `BK` or `BK[r.bucket][1]` throws on `undefined`.

### prototype/ui/index.html: SCREENS.P3, part 2: the drawer, decisions and wiring (lines 667–682)

**Purpose:** `// compare books and 2B side by side for the selected line, and let the user accept, reject or query it`

**Flow:**
```
select line ──► drawer: books-vs-2B table (differences in red) · result · why · [Accept] [Reject] [Add to purchases] [Raise query] · remark
click action ──► POST recon/decide {id, action, remark} ──► toast message ──► refresh ──► go P3 (same line selected)
[Run reconciliation] ──► confirm (replaces lines and decisions) ──► POST recon/run
```

**Code (verbatim, lines 690–705 of ui/index.html):**
```javascript
  ],note:"Tax diff = books less 2B",onSelect:r=>{const dr=$("#drawer");if(!r){dr.innerHTML="";return;}
    const cell=(a,b,f)=>{const bad=r.b_id&&r.p_id&&String(a)!==String(b);return `<span class="m${bad?" bad":""}">${f?f(a):esc(a)}</span><span class="m${bad?" bad":""}">${f?f(b):esc(b)}</span>`;};
    const acts=[];if(r.state==="open"||r.state==="query"){if(r.bucket==="PROPOSED")acts.push(["accept","Accept match",1],["reject","Reject"]);if(r.bucket==="VALUE_DIFF")acts.push(["accept","Accept difference",1]);if(r.bucket==="ONLY_2B")acts.push(["add_to_books","Add to purchases (P2)",1]);if(r.state!=="query")acts.push(["query","Raise query"]);}
    dr.innerHTML=`<h5>Books vs GSTR-2B</h5><div class="cmp"><span class="h"></span><span class="h">Books</span><span class="h">GSTR-2B</span><span>GSTIN</span>${cell(r.b_gstin||"",r.p_gstin||"")}<span>Number</span>${cell(r.b_no||"",r.p_no||"")}<span>Date</span>${cell(r.b_date||"",r.p_date||"",dmy)}<span>Type</span>${cell(r.b_type||"",r.p_type||"")}<span>Taxable</span>${cell(r.b_taxable??"",r.p_taxable??"",x=>x===""?"":inr(x))}<span>Tax</span>${cell(r.b_tax??"",r.p_tax??"",x=>x===""?"":inr(x))}</div>
    <h5>Result</h5><div class="kv"><span>Bucket</span><span>${esc(BK[r.bucket][2])}</span><span>Pass</span><span class="m">${esc(r.pass)}</span><span>State</span><span>${esc(r.state)}</span>${r.p_id?`<span>ITC in 2B</span><span>${r.p_itc?"Available":"Not available"}${r.p_rcm?" · reverse charge":""}</span>`:""}</div>
    ${r.flags?`<h5>Why</h5><div class="box">${esc(r.flags)}</div>`:""}
    ${acts.length?`<h5>Decide</h5><div class="acts" style="flex-wrap:wrap">${acts.map(([a,l,p])=>`<button class="btn${p?" pri":""}" data-a="${a}">${l}</button>`).join("")}</div>`:""}
    <h5>Working-paper remark</h5><div class="acts"><input class="w" id="rm" value="${esc(r.remark)}" aria-label="Remark"><button class="btn" data-a="note">Save</button></div>`;
    dr.querySelectorAll("[data-a]").forEach(b=>b.onclick=async()=>{const r2=await run(()=>api("/api/recon/decide",{id:r.id,action:b.dataset.a,remark:$("#rm").value}));if(r2){toast(r2.message);CTX.selP3=r.id;await refresh();go("P3");}});}});
  const filt=t=>L.filter(x=>t==="all"||(t==="work"?x.bucket!=="MATCHED"&&x.state==="open":x.bucket===t));
  g.sel=CTX.selP3??null;g.set(filt(tab));
  wireTabs(v,t=>{tab=t;CTX.tabP3=t;v.querySelectorAll(".strip button").forEach(b=>b.setAttribute("aria-selected",b.dataset.tab===t));g.set(filt(t));});
  $("#rr").onclick=async()=>{const ok=await dlg("Run reconciliation","<p>This replaces the current reconciliation lines, including decisions and remarks on them. Queries already raised stay in Q1. Continue?</p>",[["Cancel",null],["Run","y",1]]);if(ok&&await run(()=>api("/api/recon/run",{}),r=>`${r.lines} lines`)){await refresh();go("P3");}};
  $("#x3").onclick=()=>dl("R3");
  $("#drw").onclick=e=>{const w=$("#work");w.classList.toggle("nodrawer");CTX.drawer=!w.classList.contains("nodrawer");e.target.textContent=w.classList.contains("nodrawer")?"Show evidence ⟨":"Hide evidence ⟩";};
};
```

**How it works, part by part:**
1. `onSelect:r=>{const dr=$("#drawer");if(!r){dr.innerHTML="";return;}…}` — the grid calls this with the selected line, or `null` when no rows remain.
2. `const cell=(a,b,f)=>{const bad=r.b_id&&r.p_id&&String(a)!==String(b);return …;}` — builds two cells for one field. `bad` is true when both sides exist and the texts differ; the class `bad` shows the difference in red. `f` is an optional format function such as `dmy` or `inr`.
3. `cell(r.b_taxable??"",r.p_taxable??"",x=>x===""?"":inr(x))` — `??` keeps a legitimate 0 and replaces only `null` or `undefined`.
4. `const acts=[];if(r.state==="open"||r.state==="query"){if(r.bucket==="PROPOSED")acts.push(["accept","Accept match",1],["reject","Reject"]);…}` — which buttons make sense depends on the bucket. `push` adds items to the end of an array. An `ONLY_2B` line can be added to purchases (P2).
5. `acts.map(([a,l,p])=>`<button class="btn${p?" pri":""}" data-a="${a}">${l}</button>`)` — each button carries its action in `data-a`; the third value marks the main button.
6. `dr.querySelectorAll("[data-a]").forEach(b=>b.onclick=async()=>{…api("/api/recon/decide",{id:r.id,action:b.dataset.a,remark:$("#rm").value})…})` — one request with the action name and the remark. `CTX.selP3=r.id;` remembers the line so that after `go("P3")` redraws, `g.sel=CTX.selP3??null` re-selects it (line 677).
7. `const filt=t=>L.filter(x=>t==="all"||(t==="work"?x.bucket!=="MATCHED"&&x.state==="open":x.bucket===t));` — the tab filter: "all", the special "work", or a bucket name.
8. `$("#rr").onclick=…dlg("Run reconciliation",…)` — a warning first: running again replaces lines, decisions and remarks, but queries already raised stay in Q1.
9. `$("#x3").onclick=()=>dl("R3");` — `dl` downloads the report R3 as XLSX (line 1326).

**To change it safely:**
- The decision names (`accept`, `reject`, `add_to_books`, `query`, `note`) are checked in Rust. Keep them in step.

### prototype/ui/index.html: SCREENS.P4 (lines 684–686)

**Purpose:** `// show the GSTR-1 and GSTR-3B working by reusing the two report tables`

**Flow:**
```
GO P4 ──► header + two empty boxes ──► repInto(#r1,"R1") ──► repInto(#r2,"R2")
```

**Code (verbatim, lines 707–709 of ui/index.html):**
```javascript
SCREENS.P4=async v=>{v.className="main page";v.innerHTML=head("P4","GSTR-1 & 3B working","Built from the imported sales register, GSTR-1 JSON, purchase register and GSTR-2B. Review before filing.")+`<div class="pagebody"><div class="rep" id="r1"></div><div class="rep" id="r2"></div></div>`;
  await repInto($("#r1"),"R1");await repInto($("#r2"),"R2");};

```

**How it works, part by part:**
1. `<div class="rep" id="r1"></div><div class="rep" id="r2"></div>` — two empty containers.
2. `await repInto($("#r1"),"R1");await repInto($("#r2"),"R2");` — `repInto` (line 1327) fetches the report and draws its sheets as tables. P4 is therefore the R1 and R2 reports on screen, with no new logic.

**To change it safely:**
- Change the report in Rust; P4 follows automatically.

### prototype/ui/index.html: SCREENS.P5, Rate-wise ledger map (lines 687–706)

**Purpose:** `// map sales or purchases to ledgers by GST rate and supply type, in one table`

**Flow:**
```
GET /api/map?kind=sales ──► one row per (rate, supply) found in unposted documents
   each row: sales ledger · IGST · CGST · SGST · cess ledger   (saved map, else a grey suggestion)
   [Save map] ──► POST map/save      [Apply to N documents] ──► save, then POST map/apply ──► summary dialog
   [Save as firm template] / [Load firm template] ──► POST map/template/save | load
```

**Code (verbatim, lines 710–729 of ui/index.html):**
```javascript
SCREENS.P5=async v=>{
  v.className="main page";const kind=CTX.p5kind||"sales";const M=await api(`/api/map?kind=${kind}`);
  const val=(r,k)=>r.map?(r.map[k]||""):(r.suggest[k]||"");const sales=kind==="sales";
  v.innerHTML=head("P5","Rate-wise ledger map","Map sales and purchases to ledgers by GST rate and supply in one step. Tax can go to rate-wise ledgers, as for output tax: Output CGST 9% and Output SGST 9% for 18% local sales.")+`<div class="pagebody">
  <section class="sec"><div><h2>${sales?"Sales":"Purchases"}</h2><div class="lead">${M.open_docs} document(s) not yet posted; ${M.mapped_docs} carry a map. A line without a saved map shows a suggestion in grey: change it, then save. Leave a tax ledger blank to use the default in C3. An invoice with two rates posts one line per rate.</div></div>
   <div><div class="seg" id="kd"><button data-v="sales" aria-pressed="${sales}">Sales</button><button data-v="purchase" aria-pressed="${!sales}">Purchases</button></div></div></section>
  <section class="sec" style="grid-template-columns:1fr;max-width:none"><div style="overflow:auto"><table class="plain" id="mt"><thead><tr><th class="num">Rate</th><th>Supply</th><th class="num">Docs</th><th class="num">Taxable</th><th>${sales?"Sales":"Purchase"} ledger</th><th>IGST ledger</th><th>CGST ledger</th><th>SGST ledger</th><th>Cess ledger</th><th>Saved</th></tr></thead><tbody>
  ${M.rows.map((r,k)=>`<tr data-r="${k}"><td class="num">${esc(r.rate)}%</td><td>${esc(r.supply)}</td><td class="num">${r.docs}</td><td class="num">${inr(r.taxable)}</td>${["ledger","led_igst","led_cgst","led_sgst","led_cess"].map(f=>`<td><input data-f="${f}" list="ledl" data-ctx="${kind}" value="${esc(val(r,f))}" style="min-width:150px${r.map?"":";color:var(--ink3)"}"></td>`).join("")}<td>${r.map?'<span class="chip ok">yes</span>':'<span class="chip">suggested</span>'}</td></tr>`).join("")||'<tr><td colspan="10">No documents: import a register in C2.</td></tr>'}
  </tbody></table></div>
  <div class="acts" style="margin-top:10px"><button class="btn pri" id="ms">Save map</button><button class="btn" id="ma">Apply to ${M.open_docs} document(s)</button><label style="font-size:12px"><input type="checkbox" id="mo"> also replace ledgers typed by hand or given in the register</label><span class="grow"></span><button class="btn" id="tsv">Save as firm template</button><button class="btn" id="tld">Load firm template</button></div>
  <p class="why">Apply writes the plan to each document. Posting then creates any missing ledger masters first (C3), so new rate-wise ledgers appear in Tally or Zoho under Sales, Purchase or Duties &amp; Taxes.</p></section></div>${ledgerList()}`;
  v.querySelectorAll("#mt input").forEach(i=>i.oninput=()=>i.style.color="");
  $("#kd").onclick=e=>{const b=e.target.closest("button");if(b){CTX.p5kind=b.dataset.v;go("P5");}};
  const rows=()=>[...v.querySelectorAll("#mt tr[data-r]")].map(tr=>{const r=M.rows[+tr.dataset.r];const o={rate:r.rate,supply:r.supply};tr.querySelectorAll("input").forEach(i=>o[i.dataset.f]=i.value);return o;});
  $("#ms").onclick=async()=>{if(await run(()=>api("/api/map/save",{kind,rows:rows()}),r=>`${r.saved} map line(s) saved`))go("P5");};
  $("#ma").onclick=async()=>{await api("/api/map/save",{kind,rows:rows()}).catch(()=>0);const r=await run(()=>api("/api/map/apply",{kind,overwrite:$("#mo").checked}));if(!r)return;
    await dlg("Ledger map applied",`<div class="split"><div><span>mapped</span><b>${r.mapped}</b></div><div><span>kept</span><b>${r.kept}</b></div><div><span>no map line</span><b>${r.unmapped}</b></div></div>${r.kept?"<p>Kept: the ledger was typed by hand or given in the register. Tick the box to replace it.</p>":""}${Object.keys(r.missing||{}).length?`<p>Add map lines for: ${Object.entries(r.missing).map(([k,n])=>`${esc(k)} (${n})`).join(", ")}.</p>`:""}`);await refresh();go("P5");};
  $("#tsv").onclick=()=>run(()=>api("/api/map/template/save",{kind}),r=>`${r.saved} line(s) saved as the firm template`);
  $("#tld").onclick=async()=>{if(await run(()=>api("/api/map/template/load",{kind}),r=>`${r.loaded} line(s) loaded from the firm template`))go("P5");};
};
```

**How it works, part by part:**
1. `const kind=CTX.p5kind||"sales";const M=await api(`/api/map?kind=${kind}`);` — the Sales / Purchases switch is remembered in `CTX.p5kind`.
2. `const val=(r,k)=>r.map?(r.map[k]||""):(r.suggest[k]||"");` — each row has either a saved `map` or a `suggest` object from the server; this picks the value for field `k`. This is the one-step entity case: an entity with sales at 5%, 12%, 18% and 28% gets one row per rate, each mapped to its own output-tax ledgers (for example Output CGST 9% and Output SGST 9% for 18% local sales).
3. `M.rows.map((r,k)=>`<tr data-r="${k}">…${["ledger","led_igst","led_cgst","led_sgst","led_cess"].map(f=>`<td><input data-f="${f}" … value="${esc(val(r,f))}" …></td>`).join("")}…`)` — a loop inside a loop: for each map row, five inputs. `data-f` names the field. Suggested values are grey (`color:var(--ink3)`) until saved.
4. `v.querySelectorAll("#mt input").forEach(i=>i.oninput=()=>i.style.color="");` — typing in a suggested box makes it black.
5. `const rows=()=>[...v.querySelectorAll("#mt tr[data-r]")].map(tr=>{…})` — reads the table back into an array of objects: starts with `{rate,supply}` and adds each input by `data-f`. `M.rows[+tr.dataset.r]` finds the original row from the row number.
6. `#ma` — first `await api("/api/map/save",…).catch(()=>0)` (save quietly), then `api("/api/map/apply",{kind,overwrite:$("#mo").checked})`. `.checked` is a checkbox's true or false. The summary dialog shows `mapped`, `kept` (ledgers typed by hand are kept unless the box is ticked) and `no map line`.
7. `#tsv` and `#tld` — save or load a **firm template**, so a new client starts with the firm's usual rate-wise ledgers.
8. `Object.entries(r.missing||{}).map(([k,n])=>`${esc(k)} (${n})`).join(", ")` — turns an object of `{ "18%/intra": 12 }` into text.

**To change it safely:**
- Posting afterwards creates any missing ledger masters first, as the grey note under the table says. The map only chooses names.
- Ledger names must match the books exactly; the check is in C3 and the posting checker.

### prototype/ui/index.html: SCREENS.L5, Global rules: header and handlers (lines 708–709 and 718–727)

**Purpose:** `// manage rules shared by every client of the firm, and switch them on for this client`

**Flow:**
```
GET /api/global/rules ──► switch for this client (Off/On) · new/edit form · table of global rules · change log
[Test] ──► POST global/test ──► hits and disagreements on this client's rows
[Save global rule] ──► POST global/rule/save ──► rows re-classified
row buttons: edit · switch off for this client · adopt as client rule · enable/disable
order of use: client rules ► memory ► global rules ► library ► Suspense
```

**Code (verbatim, lines 708–709 of prototype/ui/index.html), the start:**
```javascript
SCREENS.L5=async v=>{
  v.className="main page";const G=await api("/api/global/rules");const on=G.client_on;
```

**Code (verbatim, lines 718–727 of prototype/ui/index.html), the handlers:**
```javascript
  const body=()=>({id:+$("#gid").value||0,pattern:$("#gp").value,ledger:$("#gl").value,vtype:$("#gv").value,direction:$("#gd").value,priority:+$("#gpr").value||100,note:$("#gn").value});
  const again=async r=>{if(r){await refresh();go("L5");}};
  $("#gon").onclick=async e=>{const b=e.target.closest("button");if(b){await run(()=>api("/api/settings",{global_rules:b.dataset.v}),"Global rules "+b.dataset.v);await api("/api/bank/reclassify",{}).catch(()=>0);again(1);}};
  $("#gt").onclick=async()=>{const r=await run(()=>api("/api/global/test",body()));if(r)$("#gres").innerHTML=`<div class="msg${r.disagree?" warn":""}">Hits ${r.hits} row(s) of this client${r.disagree?`; ${r.disagree} already sit in a different ledger`:""}.${r.sample.length?`<br>${r.sample.map(x=>`${dmy(x.txn_date)} · ${esc(x.narr)} · ${esc(x.ledger)}`).join("<br>")}`:""}</div>`;};
  $("#gs").onclick=async()=>again(await run(()=>api("/api/global/rule/save",body()),r=>`Saved G${r.id}; ${r.reclassified} row(s) re-classified`));
  v.querySelectorAll("[data-ge]").forEach(b=>b.onclick=()=>{const r=G.rules.find(x=>x.id===+b.dataset.ge);$("#gid").value=r.id;$("#gp").value=r.pattern;$("#gl").value=r.ledger;$("#gv").value=r.vtype;$("#gd").value=r.direction;$("#gpr").value=r.priority;$("#gn").value=r.note||"";$("#gp").focus();});
  v.querySelectorAll("[data-gc]").forEach(b=>b.onclick=async()=>again(await run(()=>api("/api/global/rule/client",{id:+b.dataset.gc,off:b.dataset.off==="1"}),r=>`${r.reclassified} row(s) re-classified`)));
  v.querySelectorAll("[data-ga]").forEach(b=>b.onclick=async()=>again(await run(()=>api("/api/global/adopt",{id:+b.dataset.ga}),r=>`Client rule ${r.rule_id} made; ${r.reclassified} row(s) re-classified`)));
  v.querySelectorAll("[data-gt]").forEach(b=>b.onclick=async()=>again(await run(()=>api("/api/global/rule/toggle",{id:+b.dataset.gt}),r=>`${r.reclassified} row(s) re-classified`)));
};
```

The template in lines 710–717 is four sections: the client switch, a form with hidden fields `gid` and `gpr`, the rule table, and the change log. They follow the same pattern as C1.

**How it works, part by part:**
1. `const on=G.client_on;` — whether this client uses global rules. The `seg` switch writes `aria-pressed="${!on}"` and `"${on}"`.
2. `const body=()=>({id:+$("#gid").value||0,…priority:+$("#gpr").value||100,…});` — reads the form into an object. The unary `+` converts text to a number; `||0` gives 0 when empty (0 means "new rule").
3. `const again=async r=>{if(r){await refresh();go("L5");}};` — "if the call worked, redraw". Handlers write `again(await run(...))`.
4. `#gon` — switching the client on or off saves the setting, then `api("/api/bank/reclassify",{}).catch(()=>0)` re-applies all rules to the bank rows, then redraws.
5. `#gt` Test — shows how many rows the rule would hit and how many already sit in a different ledger. **Test before save** is the safe habit.
6. `#gs` Save — the message `r=>`Saved G${r.id}; ${r.reclassified} row(s) re-classified`` uses the result of the call.
7. `[data-ge]`, `[data-gc]`, `[data-ga]`, `[data-gt]` — four groups of row buttons, each wired with `querySelectorAll(...).forEach(b=>b.onclick=…)`. `data-ge` edit (copies the rule into the form), `data-gc` toggle for this client, `data-ga` adopt as a client rule, `data-gt` enable or disable globally. A global rule is a rule that lives in the firm store, not in one client's file; **client rules always come first**.

**To change it safely:**
- A rule field added to the form needs a matching key in `body()` and in the Rust save route. The same shape is used by L1.

### prototype/ui/index.html: bankCols (lines 729–741)

**Purpose:** `// the column list of the bank statement grid`

**Flow:**
```
bankCols() ──► array of column objects ──► Grid(…, cols:bankCols())
frozen left: row no · ✓ · date     frozen right: running balance     droppable: UTR (1), Basis (4), Flags (3), Vch (6)
```

**Code (verbatim, lines 774–786 of ui/index.html):**
```javascript
function bankCols(g){return [
  {k:"src_row",h:"",min:40,ideal:40,frz:"L",cls:"rn"},tkCol,
  {k:"txn_date",h:"Date",min:86,ideal:86,frz:"L",cls:"mono",v:r=>dmy(r.txn_date)},
  {k:"narr",h:"Narration",min:170,ideal:340,flex:3,title:r=>r.narr},
  {k:"ledger",h:"Ledger",min:150,ideal:220,flex:2,cls:"ed",title:r=>r.ledger,v:r=>r.ledger==="Suspense"?'<span class="susp">Suspense</span>':esc(r.ledger)},
  {k:"vtype",h:"Vch",min:78,ideal:80,prio:6},
  {k:"debit",h:"Payment",min:104,ideal:110,num:1,money:r=>r.debit,v:r=>r.debit?inr(r.debit):""},
  {k:"credit",h:"Receipt",min:104,ideal:110,num:1,money:r=>r.credit,v:r=>r.credit?inr(r.credit):""},
  {k:"basis",h:"Basis",min:88,ideal:96,cls:"meth",prio:4},
  {k:"flag",h:"Flags",min:120,ideal:180,prio:3,title:r=>r.flag,v:r=>r.flag?`<span style="color:var(--diff)">${esc(r.flag)}</span>`:""},
  {k:"reference",h:"UTR / Ref",min:120,ideal:150,cls:"mono",prio:1},
  {k:"balance",h:"Balance",min:116,ideal:122,num:1,frz:"R",money:r=>r.balance,balance:1,v:r=>r.balance===null?"":inr(r.balance)},
];}
```

**How it works, part by part:**
1. `function bankCols(g){return [ … ];}` — a function that returns an array. It takes `g` but does not use it.
2. `tkCol` — the shared tick column (line 478), placed second.
3. `{k:"narr",…,flex:3,title:r=>r.narr}` — Narration takes the most spare width. `title` gives a tooltip with the full text.
4. `v:r=>r.ledger==="Suspense"?'<span class="susp">Suspense</span>':esc(r.ledger)` — Suspense rows are marked in colour. Suspense is the holding ledger for entries not yet classified.
5. `{k:"debit",h:"Payment",…num:1,money:r=>r.debit,v:r=>r.debit?inr(r.debit):""}` — withdrawals are shown as "Payment" and deposits as "Receipt", the Tally wording.
6. `{k:"balance",…frz:"R",money:r=>r.balance,balance:1,…}` — `balance:1` makes the totals line show the **last** balance instead of a sum (see Grid part 3).
7. `prio:1` on UTR / Ref means it is the first column to move into the drawer when space runs out.

**To change it safely:**
- Adding a column here also needs the field in the `/api/bank` rows and, for the drawer, an entry in B1's `extra` list.

### prototype/ui/index.html: ruleFromFilter (lines 742–751)

**Purpose:** `// turn the words in the filter box into a classification rule, after a test and with the user's consent`

**Flow:**
```
[Rule from filter…] ──► words in the filter? ──no──► toast "Type words in the filter first"
   ──► direction: all shown rows withdrawals? Dr · all deposits? Cr · mixed? Any
   ──► POST rule/test (pattern, direction) ──► "would hit N rows"
   ──► dialog: words · ledger · voucher type (choices depend on direction)
   ──► POST rule/save ──► server gives the number U0001, U0002… ──► re-classify ──► reload B1
```

**Code (verbatim, lines 787–796 of ui/index.html):**
```javascript
async function ruleFromFilter(g){
  const pat=g.words().toUpperCase();if(!pat){toast("Type words in the filter first, for example the counterparty name",1);return;}
  const rows=g.rows;const dr=rows.every(r=>r.debit>0),cr=rows.every(r=>r.credit>0);const dir=dr?"Dr":cr?"Cr":"Any";
  const t=await api("/api/rule/test",{pattern:pat,direction:dir,ledger:""}).catch(e=>({hits:0,disagree:0,sample:[],error:e.message}));
  const x=await dlg("Rule from filter",`<p>The filter shows <b>${rows.length}</b> row(s). A rule with the words below would hit <b>${t.hits}</b> row(s) of this client${dir!=="Any"?` (${dir==="Dr"?"withdrawals":"deposits"} only)`:""}.</p>
   <div class="form"><div class="f full"><label>Words (separate alternatives with |)</label><input data-f="pattern" value="${esc(pat)}"></div><div class="f"><label>Ledger</label><input data-f="ledger" list="ledl"></div><div class="f"><label>Voucher type</label><select data-f="vtype">${(dr?["Payment","Contra","Journal"]:cr?["Receipt","Contra","Journal"]:["Journal","Contra"]).map(v=>`<option>${v}</option>`).join("")}</select></div></div>
   <p class="why">VoucherFlow gives the rule its number (U0001, U0002, …). It re-applies rules to rows not yet posted and not set by hand.</p>${ledgerList()}`,[["Cancel",null],["Create rule","go",1]]);
  if(!x||!x.form.ledger)return;
  const r=await run(()=>api("/api/rule/save",{pattern:x.form.pattern,ledger:x.form.ledger,vtype:x.form.vtype,direction:dir}),r=>`Rule ${r.code} created; ${r.reclassified} row(s) re-classified`);if(r){await refresh();go("B1");}
}
```

**How it works, part by part:**
1. `const pat=g.words().toUpperCase();if(!pat){toast(…,1);return;}` — the rule keyword is the word part of the filter (not `>5000`), in capitals. An empty filter stops with an error toast.
2. `const dr=rows.every(r=>r.debit>0),cr=rows.every(r=>r.credit>0);const dir=dr?"Dr":cr?"Cr":"Any";` — if every shown row is a withdrawal the rule is for withdrawals only. This keeps "UPI refund" receipts from joining a "UPI payment" rule.
3. `const t=await api("/api/rule/test",{…}).catch(e=>({hits:0,disagree:0,sample:[],error:e.message}));` — the test call falls back to a harmless answer on failure.
4. The dialog lists "The filter shows N row(s). A rule with the words below would hit M row(s) of this client". The words field is `data-f="pattern"`, so the user can edit it, or add alternatives with `|`.
5. `(dr?["Payment","Contra","Journal"]:cr?["Receipt","Contra","Journal"]:["Journal","Contra"]).map(v=>`<option>${v}</option>`).join("")` — the voucher types offered fit the direction. Note the inner `v` here is a local name and does not clash with the screen's `v`.
6. `if(!x||!x.form.ledger)return;` — Cancel, or no ledger, stops. The rule is not saved without a ledger.
7. `api("/api/rule/save",{pattern:x.form.pattern,ledger:x.form.ledger,vtype:x.form.vtype,direction:dir})` — the rule number is **not** typed by the user; the server returns `r.code` (prefix `U`, for user-made rules). The toast says how many rows were re-classified.

**To change it safely:**
- The server applies rules to rows that are not posted and not set by hand. The screen text says so; keep both in line.

### prototype/ui/index.html: SCREENS.B1, Bank statement (lines 752–795)

**Purpose:** `// the main bank screen: classify rows, post them, split them, and learn from corrections`

**Flow:**
```
GET /api/bank[?account=] ──► rows R ──► tabs: All · Suspense · Flags · To post · Posted
   ──► command bar (account picker, post/export, Set ledger, Rule from filter, Split, Re-apply rules,
                    Suggest from similar rows, Ask AI (when on), Confirm suggestions)
   ──► Grid(bankCols) with filter ──► select row ──► drawer: source, classification, flags, set ledger, split lines, checks, query
   order of classification: override ► rule ► memory ► library ► Suspense
```

**Code (verbatim, lines 797–841 of ui/index.html):**
```javascript
SCREENS.B1=async v=>{
  let tab=CTX.tabB1||"all";
  const d=await api("/api/bank"+(CTX.acct?"?account="+encodeURIComponent(CTX.acct):""));CTX.acct=d.account;const R=d.rows;
  const k={all:R.length,susp:R.filter(r=>r.ledger==="Suspense"&&!DONE(r.status)).length,flag:R.filter(r=>r.flag).length,open:R.filter(r=>!DONE(r.status)).length,done:R.filter(r=>DONE(r.status)).length};
  const filt=t=>R.filter(r=>t==="all"||(t==="susp"&&r.ledger==="Suspense"&&!DONE(r.status))||(t==="flag"&&r.flag)||(t==="open"&&!DONE(r.status))||(t==="done"&&DONE(r.status)));
  const acc=d.accounts.length>1?`<select id="acc" class="btn">${d.accounts.map(a=>`<option${a.account===d.account?" selected":""}>${esc(a.account)}</option>`).join("")}</select><span class="vsep"></span>`:"";
  const cmd=`${acc}<button class="btn pri" id="pT">Post to Tally</button><button class="btn" id="pX">Export Tally XML</button><button class="btn" id="pZ">Export for Zoho</button><span id="selwhy">${why("Suspense rows cannot be posted")}</span><span class="vsep"></span><button class="btn" id="setL">Set ledger…</button><button class="btn" id="rff">Rule from filter…</button><button class="btn" id="spl">Split…</button><button class="btn" id="rc">Re-apply rules</button><button class="btn" id="chn" title="Agents in order, cheapest first; stops for you before posting">Run chain</button><button class="btn" id="sim">Suggest from similar rows</button>${S.meta.ai_mode!=="off"?'<button class="btn" id="aiS">Ask AI (masked)</button>':""}<button class="btn" id="cfm">Confirm suggestions</button><button class="ghost" id="drw">Hide evidence ⟩</button>`;
  workLayout(v,"B1","Bank statement",R.length?`${esc(d.account)} · ${dmy(R[0].txn_date)} to ${dmy(R[R.length-1].txn_date)} · ${R.length} rows · order: override → rule → memory → library → Suspense`:"Import a bank statement in C2",cmd,
    tabsHtml([["all","All",k.all],["susp","Suspense",k.susp,k.susp>0],["flag","Flags",k.flag,k.flag>0],["open","To post",k.open],["done","Posted or exported",k.done]],tab));
  if(!R.length){$("#work").outerHTML=`<div class="empty"><h3>No bank statement yet</h3>Import one in C2. Give the bank ledger's name as it appears in Tally.</div>`;return;}
  let g;g=Grid(v.querySelector("#gh"),{key:"id",multi:true,cols:bankCols(),onCheck:()=>{$("#selwhy").innerHTML=why(g.checked.size+" selected");},
    onSelect:r=>{const dr=$("#drawer");if(!r){dr.innerHTML="";return;}
      const extra=["vtype","reference"].filter(x=>g.hidden(x)&&r[x]).map(x=>`<span>${x==="vtype"?"Voucher":x==="reference"?"UTR / Ref":x[0].toUpperCase()+x.slice(1)}</span><span class="m">${esc(r[x])}</span>`).join("");
      const dir=r.debit>0?"Payment":"Receipt";
      dr.innerHTML=`<h5>Source</h5><div class="src">${esc(r.file_name)} · row ${r.src_row}
${dmy(r.txn_date)} | ${esc(r.narr)} | ${r.debit?inr(r.debit):"0.00"} | ${r.credit?inr(r.credit):"0.00"} | ${r.balance===null?"":inr(r.balance)}
sha256 ${esc(r.sha256.slice(0,4))}…${esc(r.sha256.slice(-4))} · imported ${esc(r.imported)}</div>
      <h5>Classification</h5><div class="kv"><span>Ledger</span><span>${esc(r.ledger)}</span><span>Basis</span><span class="m">${esc(r.basis)}</span>${r.mode?`<span>Mode</span><span>${esc(r.mode)}</span>`:""}${r.utr?`<span>UTR</span><span class="m">${esc(r.utr)}</span>`:""}${r.vpa?`<span>UPI ID</span><span class="m">${esc(r.vpa)}</span>`:""}${r.aflag?`<span>Auditor flags</span><span style="color:var(--diff)">${esc(r.aflag)}</span>`:""}<span>Amount</span><span class="m">${inr(r.debit||r.credit)}</span>${extra}${r.last_post?`<span>Last attempt</span><span>${esc(r.last_post)}</span>`:""}</div>
      ${r.flag?`<h5>Flags</h5><div class="box" style="border-left:3px solid var(--diff)">${esc(r.flag)}</div>`:""}
      ${DONE(r.status)?"":`<h5>Set ledger</h5><div class="acts"><input class="w" id="eL" list="ledl" value="${r.ledger==="Suspense"?"":esc(r.ledger)}" placeholder="Ledger in Tally" aria-label="Ledger"><select id="eV">${["Payment","Receipt","Contra","Journal"].filter(x=>x!==(r.debit>0?"Receipt":"Payment")).map(x=>`<option${x===r.vtype?" selected":""}>${x}</option>`).join("")}</select></div><div class="acts"><button class="btn pri" id="sL" style="white-space:nowrap">Save and teach</button></div><p class="why" style="margin:6px 0 0">Three consistent corrections for the same counterparty make a proposal in L2.</p>`}
      ${r.ledger==="(Split)"?'<h5>Split lines</h5><div id="spv" class="box">…</div>':""}${DONE(r.status)?"":'<div class="acts"><button class="btn" id="spD">Split this row…</button></div>'}
      <div id="ck"></div>
      <h5>Query to client</h5><div class="acts"><button class="btn" id="aq">Add to query register</button></div>${ledgerList()}`;
      CTX.selB1=r.id;
      if($("#spv"))api("/api/bank/split?id="+r.id).then(x=>{$("#spv").innerHTML=`<table class="plain" style="width:100%"><tbody>${x.lines.map(l=>`<tr><td>${esc(l.ledger)}</td><td>${esc(l.cc||"")}</td><td class="num">${inr(l.amount)}</td></tr>`).join("")}</tbody></table>`;});
      if($("#spD"))$("#spD").onclick=()=>splitDlg(r,async()=>{await refresh();go("B1");});
      if($("#sL"))$("#sL").onclick=async()=>{const x=await run(()=>api("/api/bank/set",{ids:[r.id],ledger:$("#eL").value,vtype:$("#eV").value}));if(x){toast(x.new_proposals?`Saved. ${x.new_proposals} new rule proposal(s) in L2`:"Saved");CTX.selB1=r.id;await refresh();go("B1");}};
      $("#aq").onclick=()=>addQuery("B1",r.id,r.txn_date,r.debit||r.credit,`${dmy(r.txn_date)} · ${inr(r.debit||r.credit)} · ${r.narr}: please give the nature of this entry and a supporting document.`);
      if(r.ledger!=="Suspense")checkPanel("bank",r.id).then(h=>{const c=$("#ck");if(c)c.innerHTML=h;});else $("#ck").innerHTML=`<h5>Checks</h5><ul class="chk"><li><span class="t" style="color:var(--open)">✕</span>Cannot post: ledger is Suspense</li></ul>`;}});
  g.sel=CTX.selB1??null;g.set(filt(tab));
  wireTabs(v,t=>{tab=t;CTX.tabB1=t;v.querySelectorAll(".strip button").forEach(b=>b.setAttribute("aria-selected",b.dataset.tab===t));g.set(filt(t));});
  const reload=async()=>{await refresh();go("B1");};
  $("#spl").onclick=()=>{const ids=[...g.checked];const r=R.find(x=>x.id===(ids.length===1?ids[0]:CTX.selB1));if(!r||ids.length>1)return toast("Select one row to split",1);if(DONE(r.status))return toast("This row is posted or exported",1);splitDlg(r,async()=>{CTX.selB1=r.id;await refresh();go("B1");});};
  $("#chn").onclick=async()=>{const r=await run(()=>api("/api/chain/run",{chain:"C1"}));if(r){await chainDlg(r);reload();}};
  $("#sim").onclick=async()=>{if(await run(()=>api("/api/bank/similar",{}),r=>`${r.suggested} Suspense row(s) given a suggestion. Confirm each one before you post.`))reload();};
  if($("#aiS"))$("#aiS").onclick=async()=>{const r=await run(()=>api("/api/ai/suggest",{ids:[...g.checked]}));if(r){await dlg("AI suggestions",`<p>Masked text only was sent. Each suggestion waits for you to confirm it.</p><table class="plain"><tbody>${r.results.map(x=>`<tr><td>#${x.id}</td><td>${esc(x.outcome)}</td></tr>`).join("")||"<tr><td>No Suspense rows to send.</td></tr>"}</tbody></table>`);reload();}};
  $("#cfm").onclick=async()=>{const sug=R.filter(r=>/^(AI|Similar|Firm)/.test(r.basis||"")&&!DONE(r.status));const pick=g.checked.size?sug.filter(r=>g.checked.has(r.id)):sug;if(!pick.length)return toast("No suggestions to confirm",1);
    const ok=await dlg("Confirm suggestions",`<p>${pick.length} row(s). Each row keeps the suggested ledger and counts as your decision for the learner.</p>`,[["Cancel",null],["Confirm","y",1]]);if(ok&&await run(()=>api("/api/bank/confirm",{ids:pick.map(r=>r.id)}),r=>`${r.confirmed} confirmed`))reload();};
  $("#pT").onclick=()=>postFlow("bank",[...g.checked],"tally",R,reload);$("#pX").onclick=()=>postFlow("bank",[...g.checked],"xml",R,reload);$("#pZ").onclick=()=>postFlow("bank",[...g.checked],"zoho",R,reload);
  $("#rff").onclick=()=>ruleFromFilter(g);
  $("#setL").onclick=async()=>{if(!g.checked.size)return toast("Select rows first",1);const x=await dlg("Set ledger",`<div class="f"><label>Ledger for ${g.checked.size} row(s)</label><input data-f="l" list="ledl"></div><div class="f" style="margin-top:8px"><label>Voucher type</label><select data-f="v"><option>Payment</option><option>Receipt</option><option>Contra</option><option>Journal</option></select></div><p class="why">Rows whose direction does not fit the voucher type are left alone.</p>${ledgerList()}`,[["Cancel",null],["Apply","a",1]]);if(x&&await run(()=>api("/api/bank/set",{ids:[...g.checked],ledger:x.form.l,vtype:x.form.v}),r=>`${r.updated} updated${r.new_proposals?`; ${r.new_proposals} proposal(s) in L2`:""}`))reload();};
  $("#rc").onclick=async()=>{if(await run(()=>api("/api/bank/reclassify",{}),r=>`${r.changed} row(s) changed`))reload();};
  const a=$("#acc");if(a)a.onchange=e=>{CTX.acct=e.target.value;go("B1");};
  $("#drw").onclick=e=>{const w=$("#work");w.classList.toggle("nodrawer");CTX.drawer=!w.classList.contains("nodrawer");e.target.textContent=w.classList.contains("nodrawer")?"Show evidence ⟨":"Hide evidence ⟩";};
};
```

> Beta 1.5: B1 has a Run chain button (`chn`). The Confirm button now also takes Firm rows and skips rows already done.

**How it works, part by part:**
1. `CTX.acct=d.account;const R=d.rows;` — the server returns the current bank account and its rows. With several accounts a `<select id="acc">` appears (`d.accounts.length>1?…:""`); changing it sets `CTX.acct` and calls `go("B1")`.
2. `const k={all:…,susp:…,flag:…,open:…,done:…};` and `filt` — counts and tab filters. "Suspense" counts only rows not yet posted.
3. `const cmd=`${acc}<button …>`…` — the command bar. `${S.meta.ai_mode!=="off"?'<button class="btn" id="aiS">Ask AI (masked)</button>':""}` shows the AI button only when AI is on for the client.
4. `if(!R.length){$("#work").outerHTML=…;return;}` — empty-state message when nothing is imported.
5. `let g;g=Grid(…{key:"id",cols:bankCols(),…})` — `g` is declared first so that handlers inside the options can use it. `onCheck` shows how many rows are ticked.
6. `onSelect:r=>{…}` — builds the drawer from several small strings: `extra` (fields that the grid dropped), the source line (file, row number, truncated sha256 of the row for evidence), classification (`r.basis` shows how the ledger was chosen), flags, a Set-ledger box with a voucher-type select, split lines if the row is split, query button.
7. `CTX.selB1=r.id;` — remembered so a redraw reselects the same row (line 775).
8. `if($("#spv"))api("/api/bank/split?id="+r.id).then(x=>{…})` — for a split row, fetch and show the lines. The `if($("#x"))` test guards against an element that is not there.
9. `if(r.ledger!=="Suspense")checkPanel("bank",r.id).then(h=>{…});else $("#ck").innerHTML=…` — a row in Suspense cannot be posted, so the panel says so instead of calling the server.
10. `#sim` "Suggest from similar rows" fills Suspense rows with suggestions based on similar narrations; `#cfm` "Confirm suggestions" turns suggestions (basis starts with `AI` or `Similar`, tested by the regular expression `/^(AI|Similar)/`) into the user's decision, which is what the learner then learns from.
11. `#rff` calls `ruleFromFilter(g)`; `#setL` sets one ledger and voucher type on all ticked rows (`/api/bank/set`) and reports `new_proposals`, the rule proposals the learner created in L2; `#rc` re-applies all rules.
12. `$("#pT").onclick=()=>postFlow("bank",[...g.checked],"tally",R,reload);` — same flow as sales and purchases, with `table` equal to `"bank"`.

**To change it safely:**
- Selection by filter is how bulk classification works: filter, tick all (header box), Set ledger or Rule from filter. Keep `g.rows` (the filtered rows) as the base for those buttons.
- The `basis` text is matched by `/^(AI|Similar)/`; a new suggestion source with a different prefix would not be confirmable.

### prototype/ui/index.html: SCREENS.B2, Suspense groups (lines 797–813)

**Purpose:** `// group Suspense rows by counterparty and give a whole group a ledger, or a new ledger, at once`

**Flow:**
```
GET /api/suspense ──► groups [{key, dir, rows}] ──► one section per group: key · count · total · ledger box · voucher type
[Apply to N] ──► POST bank/set for all rows of the group ──► redraw
[New ledger…] ──► groups list (Tally groups or Zoho types) + a suggested name ──► dialog ──► POST masters/group ──► POST bank/set
[Query client] ──► addQuery for the group
```

**Code (verbatim, lines 843–859 of ui/index.html):**
```javascript
SCREENS.B2=async v=>{
  v.className="main page";const G=await api("/api/suspense");
  v.innerHTML=head("B2","Suspense groups","Suspense rows grouped by the words that identify the counterparty. Give a whole group a ledger at once; each row still counts as a correction for the learner.")+`<div class="pagebody">${G.length?G.map((g,i)=>`<section class="sec" style="grid-template-columns:300px 1fr"><div><h2 style="font-family:var(--f-num)">${esc(g.key)}</h2><div class="lead">${g.rows.length} row(s) · ${g.dir==="Dr"?"payments":"receipts"} · ${inr(g.rows.reduce((s,r)=>s+r.debit+r.credit,0))}</div>
   <div class="acts" style="margin-top:10px"><input class="w" data-g="${i}" list="ledl" placeholder="Ledger in Tally" style="flex:1;border:1px solid var(--line);border-radius:4px;padding:5px 8px"><select data-v="${i}" class="btn">${(g.dir==="Dr"?["Payment","Contra","Journal"]:["Receipt","Contra","Journal"]).map(x=>`<option>${x}</option>`).join("")}</select></div><div class="acts"><button class="btn pri" data-apply="${i}">Apply to ${g.rows.length}</button><button class="btn" data-nl="${i}">New ledger…</button><button class="btn" data-q="${i}">Query client</button></div></div>
   <div><table class="plain"><tbody>${g.rows.map(r=>`<tr><td style="font-family:var(--f-num);white-space:nowrap">${dmy(r.txn_date)}</td><td>${esc(r.narr)}</td><td class="num" style="font-family:var(--f-num);text-align:right">${inr(r.debit||r.credit)}</td></tr>`).join("")}</tbody></table></div></section>`).join(""):`<div class="empty"><h3>No rows in Suspense</h3>Every bank row has a ledger.</div>`}</div>${ledgerList()}`;
  v.querySelectorAll("[data-apply]").forEach(b=>b.onclick=async()=>{const i=+b.dataset.apply;const l=v.querySelector(`[data-g="${i}"]`).value;const vt=v.querySelector(`[data-v="${i}"]`).value;
    if(await run(()=>api("/api/bank/set",{ids:G[i].rows.map(r=>r.id),ledger:l,vtype:vt}),r=>`${r.updated} row(s) set${r.new_proposals?`; ${r.new_proposals} proposal(s) in L2`:""}`)){await refresh();go("B2");}});
  v.querySelectorAll("[data-nl]").forEach(b=>b.onclick=async()=>{const g=G[+b.dataset.nl];const zo=S.meta.books==="zoho";const GR=await api(`/api/coa/groups?books=${zo?"zoho":"tally"}`);
    const sg=await api(`/api/coa/suggest?q=${encodeURIComponent(g.key)}&ctx=${g.dir==="Dr"?"bank_dr":"bank_cr"}&limit=1`).catch(()=>[]);const nm=v.querySelector(`[data-g="${b.dataset.nl}"]`).value||(sg[0]?"":"");
    const x=await dlg("New ledger",`<p>For ${g.rows.length} ${g.dir==="Dr"?"payment(s)":"receipt(s)"} described <b>${esc(g.key)}</b>. VoucherFlow creates the ledger in ${zo?"Zoho Books":"Tally"} before it posts these rows.</p>
     <div class="form"><div class="f full"><label>Ledger name</label><input data-f="name" id="nlN" value="${esc(nm)}" list="ledl"></div><div class="f"><label>${zo?"Account type":"Tally group"}</label><select data-f="grp" id="nlG"><option value="">(choose)</option>${GR.groups.map(o=>`<option value="${esc(o.value)}">${esc(o.name)}</option>`).join("")}</select></div><div class="f"><label>Voucher type</label><select data-f="vt">${(g.dir==="Dr"?["Payment","Contra","Journal"]:["Receipt","Contra","Journal"]).map(o=>`<option>${o}</option>`).join("")}</select></div></div><p class="why" id="nlW"></p>${ledgerList()}`,[["Cancel",null],["Create and apply","go",1]]);
    if(!x)return;if(!x.form.name.trim()||!x.form.grp){toast("Give the ledger name and its group",1);return;}
    if(!await run(()=>api("/api/masters/group",zo?{name:x.form.name,zoho_type:x.form.grp}:{name:x.form.name,tally_group:x.form.grp})))return;
    if(await run(()=>api("/api/bank/set",{ids:g.rows.map(r=>r.id),ledger:x.form.name,vtype:x.form.vt}),r=>`Ledger ${x.form.name} defined; ${r.updated} row(s) set`)){await loadLedgers();await refresh();go("B2");}});
  if(!CTX.nlw)CTX.nlw=1,document.addEventListener("change",async e=>{if(e.target.id!=="nlN")return;const r=await api(`/api/coa/guess?name=${encodeURIComponent(e.target.value)}`).catch(()=>null);const sel=$("#nlG");if(!r||!sel)return;const val=S.meta.books==="zoho"?r.zoho_type:r.tally_group;if(val){sel.value=val;$("#nlW").textContent="Group suggested from "+r.basis+". Change it if it is wrong.";}});
  v.querySelectorAll("[data-q]").forEach(b=>b.onclick=()=>{const g=G[+b.dataset.q];addQuery("B2",g.rows[0].id,g.rows[0].txn_date,g.rows.reduce((s,r)=>s+r.debit+r.credit,0),`${g.rows.length} ${g.dir==="Dr"?"payment(s)":"receipt(s)"} described "${g.key}" totalling ${inr(g.rows.reduce((s,r)=>s+r.debit+r.credit,0))}: please tell us who this is and what for.`);});
};
```

**How it works, part by part:**
1. `G.length?G.map((g,i)=>`<section …>`).join(""):`<div class="empty">…`` — one section per group, or a "No rows in Suspense" message.
2. `g.rows.reduce((s,r)=>s+r.debit+r.credit,0)` — the group total in paise. The voucher-type list depends on the direction (`g.dir==="Dr"`), as in `ruleFromFilter`.
3. `data-g="${i}"`, `data-v="${i}"`, `data-apply="${i}"`, `data-nl="${i}"`, `data-q="${i}"` — the group number `i` is put into each control's data attribute. A handler reads `+b.dataset.apply` to find its group `G[i]`, then finds the ledger box with a template selector: `` v.querySelector(`[data-g="${i}"]`) ``.
4. `#data-apply` handler — one request for every row id in the group: `ids:G[i].rows.map(r=>r.id)`. The toast reports `new_proposals`: each row still counts as a correction for the learner, which may create rule proposals in L2.
5. `[data-nl]` New ledger — the user can **define a new ledger from the Suspense group**. It reads the group list for the right books (`zo?"zoho":"tally"`), asks the suggester for a name (`/api/coa/suggest … limit=1`), shows a dialog (name, group or account type, voucher type), then makes two calls: `/api/masters/group` (record the new ledger and its group) and `/api/bank/set` (assign it to the rows). The ledger is created in Tally or Zoho **before** posting these rows.
6. Line 811: `if(!CTX.nlw)CTX.nlw=1,document.addEventListener("change",…)` — registers one document-wide listener the first time only (the flag `CTX.nlw`). When the user types a new ledger name, it calls `/api/coa/guess?name=` and pre-selects the likely group.
7. `[data-q]` — raises a query for the whole group; the amount is the sum of the group.

**To change it safely:**
- The groups come from the server; the key is the words that identify the counterparty. Changing the key logic is a Rust change.

### prototype/ui/index.html: SCREENS.B4, Bank formats (lines 815–816, 820 and 828–836)

**Purpose:** `// let the user say which column is which for a bank whose statement is not read automatically`

**Flow:**
```
GET /api/presets ──► table of formats + form
choose a sample file ──► POST presets/sample ──► first rows + guessed columns ──► dropdowns of the file's headings
[Accept] ──► read bank name, date order, each data-k dropdown ──► POST presets ──► go B4
edit / delete a format ──► form(p) / confirm dialog
(the after("B4",…) add-on lists "Statement profiles learned", the formats the app saved by itself)
```

**Code (verbatim, lines 815–816 of prototype/ui/index.html), the start:**
```javascript
SCREENS.B4=async v=>{
  v.className="main page";const P=await api("/api/presets");
```

**Code (verbatim, line 820 of prototype/ui/index.html), the list of fields:**
```javascript
  const F=[["date","Date",1],["narr","Narration",1],["reference","Cheque or reference no",0],["debit","Withdrawal (debit)",0],["credit","Deposit (credit)",0],["amount","Amount (one column for both)",0],["drcr","Dr/Cr mark for that amount",0],["balance","Balance",0]];
```

**Code (verbatim, lines 828–836 of prototype/ui/index.html), the handlers:**
```javascript
    $("#psb").onclick=()=>$("#ps").click();
    $("#ps").onchange=async e=>{const f=e.target.files[0];if(!f)return;const r=await run(async()=>{const res=await fetch(`/api/presets/sample?name=${encodeURIComponent(f.name)}&t=${TOKEN}`,{method:"POST",body:await f.arrayBuffer(),headers:{"X-VF-Token":TOKEN}});const j=await res.json();if(!res.ok||j.error)throw new Error(j.error||res.statusText);return j;});if(!r)return;
      let hr=r.header_row>=0?r.header_row:r.rows.findIndex(x=>x.filter(c=>c.trim()).length>=4);if(hr<0)hr=0;const H=r.rows[hr].filter(c=>c.trim());const g={name:$("#pn").value||p.name,date_order:$("#po").value};for(const[k,ix]of Object.entries(r.guess||{}))g[k]=r.rows[hr][ix];form(g,H,r.rows);};
    $("#pc2").onclick=()=>go("B4");
    $("#pa").onclick=async()=>{const o={name:$("#pn").value.trim(),date_order:$("#po").value};$("#pf").querySelectorAll("[data-k]").forEach(x=>o[x.dataset.k]=x.value);if(await run(()=>api("/api/presets",o),"Bank format saved"))go("B4");};};
  form(null,[],[]);
  v.querySelectorAll("[data-ed]").forEach(b=>b.onclick=()=>{const p=P.find(x=>x.name===b.dataset.ed);form(p,[],[]);});
  v.querySelectorAll("[data-del]").forEach(b=>b.onclick=async()=>{const ok=await dlg("Delete bank format",`<p>Delete the format for ${esc(b.dataset.del)}? Statements already imported do not change.</p>`,[["Cancel",null],["Delete","y",1]]);if(ok&&await run(()=>api("/api/presets/delete",{name:b.dataset.del}),"Deleted"))go("B4");});
};
```

**How it works, part by part:**
1. `const F=[["date","Date",1],…]` — the fields to map as `[key, label, required]`. The form (line 821 onward, a function `form(p,heads,rows)`) is drawn from this list with `F.map(([k,l,req])=>…)`; each dropdown has `data-k` equal to the key.
2. `form(null,[],[])` (line 833) — the first draw: an empty form, with dropdowns that offer only "(not in this statement)" until a sample is chosen.
3. `$("#psb").onclick=()=>$("#ps").click();` — a visible button clicks a hidden file input.
4. `#ps` change — sends the sample file's bytes to the server with a direct `fetch` (not `api()`, because the body is raw bytes) and gets `rows`, `header_row` and `guess` back.
5. `let hr=r.header_row>=0?r.header_row:r.rows.findIndex(x=>x.filter(c=>c.trim()).length>=4);if(hr<0)hr=0;` — the header row: the one the server found, else the first row with at least 4 non-empty cells.
6. `for(const[k,ix]of Object.entries(r.guess||{}))g[k]=r.rows[hr][ix];form(g,H,r.rows);` — for each guessed field, copy the heading text from the header row (`ix` is the column index), then redraw the form with those headings preselected.
7. `#pa` Accept — `const o={name:…,date_order:…};` then `querySelectorAll("[data-k]").forEach(x=>o[x.dataset.k]=x.value)` copies every dropdown into the object, and `api("/api/presets",o)` saves. A format applies to **every client** on this PC.
8. `v.querySelectorAll("[data-ed]")` and `[data-del]` — edit loads the saved format into the form; delete asks first and says that statements already imported do not change.

**To change it safely:**
- Field keys (`date`, `narr`, `reference`, `debit`, `credit`, `amount`, `drcr`) are the names the Rust reader expects.
- The learned-profile add-on and this manual form are two sources of the same idea: a remembered bank layout.

### prototype/ui/index.html: SCREENS.B3, Statement checks (lines 837–842 and 847–856)

**Purpose:** `// compare opening and closing balances with the statement, and record balances the user supplies`

**Flow:**
```
GET /api/bank + /api/batches + /api/bank_accounts
   per account: opening (stated) · receipts − payments · computed closing · closing per bank · difference
   ──► tables: balances, statements imported with balance checks, flagged rows (cash deposits needing a source)
[Edit balances] ──► dialog (opening, as-at date, closing, source note) ──► POST bank_account/set ──► audit trail
```

**Code (verbatim, lines 837–842 of prototype/ui/index.html), the calculation:**
```javascript
SCREENS.B3=async v=>{
  v.className="main page";const d=await api("/api/bank"+(CTX.acct?"?account="+encodeURIComponent(CTX.acct):""));const b=(await api("/api/batches")).filter(x=>x.kind==="bank");
  const fl=d.rows.filter(r=>r.flag);const A=await api("/api/bank_accounts");
  const diffc=(x,y)=>x===null||x===undefined||y===null||y===undefined?"":x-y;
  const accRows=A.map((a,i)=>{const cl=(a.opening||0)+a.receipts-a.payments;const df=diffc(a.closing,cl);const im=a.implied!==null&&a.opening!==null&&a.implied!==a.opening;
    return `<tr><td>${esc(a.account)}<div class="why" style="margin:2px 0 0">${a.opening_date?"Opening before "+dmy(a.opening_date)+": ":""}${esc(a.opening_source||"")}</div></td><td class="num">${a.opening===null?'<span style="color:var(--open)">not set</span>':inr(a.opening)}${im?`<div style="color:var(--diff)">first row: ${inr(a.implied)}</div>`:""}</td><td class="num">${inr(a.receipts)}</td><td class="num">${inr(a.payments)}</td><td class="num">${inr(cl)}</td><td class="num">${a.closing===null?'<span style="color:var(--diff)">not given</span>':inr(a.closing)}</td><td class="num${df!==""&&df!==0?" xdiff":""}">${df===""?"":inr(df)}</td><td><button class="btn" data-ob="${i}">Edit</button></td></tr>`;}).join("");
```

**Code (verbatim, lines 847–856 of prototype/ui/index.html), the edit dialog and wiring:**
```javascript
  const edit=async a=>{a=a||{account:"",opening:null,opening_date:"",closing:null,note:""};
    const x=await dlg(a.account?"Balances: "+a.account:"Add bank account",`${a.account?"":`<div class="f"><label>Bank ledger name in Tally</label><input data-f="account" list="ledl"></div>`}
      <div class="f"><label>Opening balance (overdraft: write a minus sign)</label><input data-f="opening" value="${a.opening===null?"":inr(a.opening).replace(/,/g,"")}" placeholder="e.g. 245000.00"></div>
      <div class="f" style="margin-top:8px"><label>As at (DD-MM-YYYY)</label><input data-f="opening_date" value="${esc(dmy(a.opening_date||""))}" placeholder="01-04-2026"></div>
      <div class="f" style="margin-top:8px"><label>Closing balance as per bank (empty: keep the statement figure)</label><input data-f="closing" value="" placeholder="${a.closing===null?"":inr(a.closing).replace(/,/g,"")}"></div>
      <div class="f" style="margin-top:8px"><label>Source of these figures (for the audit trail)</label><input data-f="note" value="${esc(a.note||"")}" placeholder="e.g. Audited balance sheet 31-03-2026"></div>${ledgerList()}`,[["Cancel",null],["Save","s",1]]);
    if(x&&await run(()=>api("/api/bank_account/set",{...x.form,account:a.account||x.form.account}),"Saved. Recorded in the audit trail"))go("B3");};
  v.querySelectorAll("[data-ob]").forEach(btn=>btn.onclick=()=>edit(A[+btn.dataset.ob]));
  $("#obNew").onclick=()=>edit(null);$("#obR10").onclick=()=>go("R10");
};
```

The three section templates (lines 843–846) follow the usual pattern.

**How it works, part by part:**
1. `const b=(await api("/api/batches")).filter(x=>x.kind==="bank");` — `(await …)` in brackets lets you call `.filter` on the awaited result at once.
2. `const diffc=(x,y)=>x===null||x===undefined||y===null||y===undefined?"":x-y;` — a difference that stays blank if either side is missing.
3. `const accRows=A.map((a,i)=>{const cl=(a.opening||0)+a.receipts-a.payments;const df=diffc(a.closing,cl);…})` — the computed closing is opening plus receipts minus payments. The difference against the bank's closing figure is the check; `im` flags an opening balance that disagrees with what the first row of the statement implies.
4. `const edit=async a=>{a=a||{account:"",…};…}` — one function for "edit" and "add": a `null` argument is replaced by an empty account.
5. `value="${a.opening===null?"":inr(a.opening).replace(/,/g,"")}"` — shows the stored paise as plain rupees without commas, so the user can edit them.
6. `api("/api/bank_account/set",{...x.form,account:a.account||x.form.account})` — object spread: copy all dialog fields, then set `account` from the existing record or the typed one. The toast says the entry is recorded in the audit trail.
7. `[data-ob]` buttons call `edit(A[+btn.dataset.ob])`, `#obNew` calls `edit(null)`, `#obR10` jumps to report R10, Receipts and Payments.

**To change it safely:**
- Amounts typed here are parsed on the server. Keep the `"minus sign for an overdraft"` hint in step with that parser.

### prototype/ui/index.html: SCREENS.L4, Learner health (lines 858–864 and 871–876)

**Purpose:** `// show how well rules and memory classify bank rows, including the ledger-suggestion test`

**Flow:**
```
GET /api/learner/eval ──► coverage (how each row got its ledger) · replay test · per-rule precision · corrections
GET /api/learner/suggest_test ──► with learning vs without learning: first-suggestion hit and top-3 hit
[Age rules] ──► POST learner/age ──► dialog of suspended rules
```

**Code (verbatim, lines 858–864 of prototype/ui/index.html), the helpers:**
```javascript
SCREENS.L4=async v=>{
  v.className="main page";const E=await api("/api/learner/eval");
  const pct=(a,b)=>b?Math.round(100*a/b)+"%":"–";
  const sc=(t,x,note)=>`<tr><td>${t}</td><td class="num">${x.golden}</td><td class="num">${x.answered}</td><td class="num">${x.correct}</td><td class="num"><b>${pct(x.correct,x.answered)}</b></td><td class="num">${pct(x.answered,x.golden)}</td><td>${note}</td></tr>`;
  const tot=E.coverage.reduce((a,c)=>a+c.n,0);
  const pr=E.per_rule.map(r=>{const p=r.hits+r.overridden?r.hits/(r.hits+r.overridden):1;const bad=r.overridden>=3&&p<.8;
    return `<tr><td>${r.id}</td><td class="mono">${esc(r.pattern)}</td><td>${esc(r.ledger)}</td><td>${esc(r.origin)}${r.active?"":" · off"}</td><td class="num">${r.hits}</td><td class="num">${r.overridden}</td><td class="num">${pct(r.hits,r.hits+r.overridden)}</td><td>${bad?'<span class="chip open">Review the rule</span>':r.hits?'<span class="chip ok">OK</span>':'<span class="chip">No hits</span>'}</td></tr>`;}).join("");
```

**Code (verbatim, lines 871–876 of prototype/ui/index.html), the suggestion test and wiring:**
```javascript
  const T=await api("/api/learner/suggest_test").catch(()=>null);
  if(T){const st=(t,x)=>`<tr><td>${t}</td><td class="num">${x.rows}</td><td class="num">${x.hit1}</td><td class="num"><b>${pct(x.hit1,x.rows)}</b></td><td class="num">${x.hit3}</td><td class="num"><b>${pct(x.hit3,x.rows)}</b></td></tr>`;
   v.querySelector(".pagebody").insertAdjacentHTML("beforeend",`<section class="sec"><div><h2>Ledger suggestion test</h2><div class="lead">For each row a person classified, VoucherFlow asks the suggester for three ledgers. First = the person's ledger is the first suggestion. Top 3 = it is one of the three. "Without learning" uses only the books and the chart library, so it is a fair test.</div></div><div><table class="plain"><thead><tr><th>Test</th><th class="num">Rows</th><th class="num">First</th><th class="num">Share</th><th class="num">Top 3</th><th class="num">Share</th></tr></thead><tbody>${st("With this client's learning",T.with_learning)}${st("Without learning (fair)",T.without_learning)}</tbody></table>${T.without_learning.missed.length?`<h3 style="margin-top:12px">Missed without learning</h3><table class="plain"><thead><tr><th>Narration</th><th>Person</th><th>First suggestion</th></tr></thead><tbody>${T.without_learning.missed.map(m=>`<tr><td>${esc(m.narr)}</td><td>${esc(m.person)}</td><td>${esc(m.first)}</td></tr>`).join("")}</tbody></table>`:""}</div></section>`);}
  $("#toL1").onclick=()=>go("L1");
  $("#age").onclick=async()=>{const r=await run(()=>api("/api/learner/age",{}));if(r){await dlg("Rule ageing",r.suspended.length?`<p>Suspended:</p><ul>${r.suspended.map(x=>`<li>${esc(x.pattern)} → ${esc(x.ledger)}: ${esc(x.why)}</li>`).join("")}</ul><p>Turn a rule on again in L1 if it is still correct.</p>`:"<p>No rule meets the suspension conditions: 5 or more decisions with less than 60% kept, or no match for 180 days.</p>");refresh();go("L4");}};
};
```

The five section templates (lines 865–870) hold the tables.

**How it works, part by part:**
1. `const pct=(a,b)=>b?Math.round(100*a/b)+"%":"–";` — a percentage that shows a dash instead of dividing by zero.
2. `const sc=(t,x,note)=>`<tr>…`` — one row of the replay test: `golden` (rows a person classified), `answered` (rows the machine answered), `correct`. **Precision** is correct over answered; **coverage** is answered over golden.
3. `const tot=E.coverage.reduce((a,c)=>a+c.n,0);` — total rows for the coverage percentages.
4. `const p=r.hits+r.overridden?r.hits/(r.hits+r.overridden):1;const bad=r.overridden>=3&&p<.8;` — a rule's precision, and the "review this rule" test (3 or more overrides and below 80%). `x?a:b` reads a number as true or false.
5. `const T=await api("/api/learner/suggest_test").catch(()=>null);if(T){…}` — the suggestion test is optional; an old server without it just skips the section. `insertAdjacentHTML("beforeend",…)` adds the section after the page is drawn.
6. `st("With this client's learning",T.with_learning)` and `st("Without learning (fair)",T.without_learning)` — two rows: the suggester using the client's memory, and using only the books and the chart-of-accounts library, which is a fair test of the library. `hit1` is the share where the person's ledger was the first suggestion; `hit3` where it was in the top three.
7. `#age` — "rule ageing": suspends rules with 5 or more decisions and less than 60% kept, or no match for 180 days (text shown in the dialog).

**To change it safely:**
- This screen only reads results. The scoring is in Rust; changing a label here does not change a score.

### prototype/ui/index.html: after() and the three add-ons (lines 878–895)

**Purpose:** `// bolt extra sections onto a finished screen without editing that screen's own function`

**Flow:**
```
after("C1", fn) ──► f = old SCREENS.C1 ──► SCREENS.C1 = new function:
        await f(v)  (draw the original) ──► find .pagebody ──► await fn(v, pagebody)  (add more)
add-ons:  B4 ► "Statement profiles learned"     C2 ► "Returns into books" (GSTR-1 / GSTR-2B JSON to books)
          C1 ► client folder box, data-folder section, folder shown on cards
```

**Code (verbatim, lines 924–941 of ui/index.html):**
```javascript
const after=(ref,fn)=>{const f=SCREENS[ref];SCREENS[ref]=async v=>{await f(v);const pb=v.querySelector(".pagebody")||v;await fn(v,pb);};};
after("B4",async(v,pb)=>{const P=await api("/api/bank/profiles").catch(()=>[]);pb.insertAdjacentHTML("beforeend",`<section class="sec" style="grid-template-columns:1fr;max-width:none"><div><h2>Statement profiles learned</h2><div class="lead">When a statement reads cleanly (the balance carries row to row), VoucherFlow saves its layout as a profile, for example CB_BKST_V1 for Canara Bank. The next statement with the same layout is recognised by name. A new layout from the same bank becomes the next version.</div></div>
 <table class="plain"><thead><tr><th>Profile</th><th>Bank</th><th>Read as</th><th>Column headings</th><th class="num">Rows</th><th class="num">Uses</th><th>First file</th><th>Last used</th></tr></thead><tbody>${P.map(p=>`<tr><td class="mono">${esc(p.name)}</td><td>${esc(p.bank)}</td><td>${esc(p.kind.toUpperCase())}</td><td class="mono">${esc(p.fingerprint)}</td><td class="num">${p.rows}</td><td class="num">${p.uses}</td><td>${esc(p.first_file)}</td><td>${esc(p.last_used)}</td></tr>`).join("")||'<tr><td colspan="8">No profiles yet. Import a statement in C2.</td></tr>'}</tbody></table></section>`);});
after("C2",async(v,pb)=>{const B=await api("/api/books/status").catch(()=>null);if(!B)return;
 pb.insertAdjacentHTML("afterbegin",`<section class="sec"><div><h2>Returns into books</h2><div class="lead">Build the books from the GST returns when the client has no registers (reverse-engineered accounting). This is separate from bank statements.</div></div>
 <div><table class="plain"><tbody><tr><td><b>GSTR-1 JSON</b> → sales</td><td>${B.g1_sales} sales document(s) from GSTR-1 (B2B, B2CL, exports, credit and debit notes); ${B.g1_other} summary or amendment record(s) kept for R11 only</td><td><span class="chip ok">on import</span></td></tr>
 <tr><td><b>GSTR-2B JSON</b> → purchases</td><td>${B.b2b} invoice(s) in 2B; ${B.b2b_booked} booked as purchases; ${B.b2b_open} with ITC available not yet in the purchase register</td><td><label style="font-size:12px"><input type="checkbox" id="itc" checked> ITC available only</label> <button class="btn pri" id="b2b"${B.b2b?"":" disabled"}>Book 2B invoices as purchases</button></td></tr></tbody></table>
 <p class="why">Import the JSON files in the inbox below. Reverse-charge invoices are not booked: pass a journal for them. Then map ledgers in P5 and post from P1 and P2.</p></div></section>`);
 $("#b2b").onclick=async()=>{const r=await run(()=>api("/api/books/from_2b",{itc_only:$("#itc").checked}),r=>r.message+(r.rcm_left?` ${r.rcm_left} reverse-charge invoice(s) left for a journal.`:""));if(r){await refresh();go("C2");}};});
after("C1",async(v,pb)=>{
 pb.querySelector("#nFy").closest(".f").insertAdjacentHTML("afterend",`<div class="f full"><label>Folder for this client (optional)</label><input id="nDir" placeholder="Paste a folder, for example D:\\Synced\\Clients\\Acme"><div class="hint">The workspace, its backups, inbox and outbox are kept there. Leave it blank to use the data folder below.</div></div>`);
 $("#nGo").onclick=async()=>{if(await run(()=>api("/api/client/create",{name:$("#nName").value,gstin:$("#nG").value,fy:$("#nFy").value,folder:$("#nDir").value}),"Workspace created")){await refresh();go("C2");}};
 pb.insertAdjacentHTML("beforeend",`<section class="sec"><div><h2>Data folder</h2><div class="lead">Where VoucherFlow keeps clients, the firm store and settings. The default is the data folder beside the program. Paste any folder, for example on a synced drive. The change applies after a restart.</div></div>
 <div class="form"><div class="f full"><label>Now in use</label><input readonly value="${esc(S.data_dir)}"></div><div class="f full"><label>New data folder</label><input id="dDir" placeholder="Paste a full folder path"></div><div class="f row"><button class="btn" id="dGo">Use this folder</button><button class="btn" id="dDef">Back to the default</button></div><div class="hint full">Setting saved in ${esc(S.data_cfg)}. Keep synced folders paused while VoucherFlow posts.</div></div></section>`);
 $("#dGo").onclick=()=>run(()=>api("/api/datafolder",{path:$("#dDir").value}),r=>r.message);
 $("#dDef").onclick=()=>run(()=>api("/api/datafolder",{path:""}),r=>r.message);
 v.querySelectorAll(".card").forEach(c=>{const cl=(S.clients||[]).find(x=>x.file===c.dataset.file);if(cl&&cl.folder)c.insertAdjacentHTML("beforeend",`<p>Folder: ${esc(cl.folder)}</p>`);});});

```

**How it works, part by part:**
1. `const after=(ref,fn)=>{const f=SCREENS[ref];SCREENS[ref]=async v=>{await f(v);…await fn(v,pb);};};` — takes the current screen function `f`, then **replaces** the entry with a wrapper that calls `f` first and `fn` second. The wrapper remembers `f` (a closure). This is a decorator.
2. `const pb=v.querySelector(".pagebody")||v;` — the place to add things; falls back to `v`.
3. `after("B4",…)` — fetches `/api/bank/profiles` (formats the app learned by itself from correctly read PDF or sheet statements) and appends a table with `insertAdjacentHTML("beforeend",…)`.
4. `after("C2",…)` — `const B=await api("/api/books/status").catch(()=>null);if(!B)return;` then `insertAdjacentHTML("afterend"…"afterbegin")` puts a dedicated "Returns into books" section at the top: GSTR-1 JSON gives sales, GSTR-2B JSON gives purchases (`itc_only` checkbox). The button `#b2b` posts `/api/books/from_2b`. This is the reverse-engineered accounting path, kept apart from bank statements.
5. `after("C1",…)` — `closest(".f").insertAdjacentHTML("afterend",…)` adds a "Folder for this client" box after the Financial year field, then **replaces** the `#nGo` handler so the create call also sends `folder:$("#nDir").value`. A second section lets the user paste any data folder (`/api/datafolder`; an empty path means the default beside the program). The last line adds `Folder: …` to each client card.
6. Note the order: because the add-on runs after the original, it can reassign `.onclick` of an element the original wired, and the add-on's version wins.

**To change it safely:**
- If you edit a screen's ids (`nFy`, `nGo`, `.pagebody`), update its add-on too. Larger additions are clearer inside the screen itself.

### prototype/ui/index.html: help: mk, the HELP array and H1 (lines 897–921, 1093–1102)

**Purpose:** `// store the help topics as data, draw a sample screen picture for each, and show them in a help screen`

**Flow:**
```
HELP = [ {id, t:title, refs:[screen codes], mock:{…}|null, body:"html"}, … ]
helpFor(ref) ──► topic id whose refs include the screen (else "flow")      F1 ──► CTX.help = helpFor(CUR) ──► go H1
H1: topic buttons on the left ──► show(id): title · links to screens · mk(mock) picture · body
mk(o): draws a small fake screen (title bar, buttons, tabs, table, form, drawer) from a few lists
```

**Code (verbatim, lines 897–905 of prototype/ui/index.html), mk:**
```javascript
function mk(o){
  const cmd=o.cmd?`<div class="cm">${o.cmd.map(b=>`<span class="${b===o.hl?"on":""}">${esc(b)}</span>`).join("")}</div>`:"";
  const tabs=o.tabs?`<div class="ts">${o.tabs.map(t=>`<span>${esc(t)}</span>`).join("")}</div>`:"";
  const fr=o.freeze||[];
  const grid=o.cols?`<table><thead><tr>${o.cols.map(c=>`<th class="${fr.includes(c)?"fr":""}">${esc(c)}</th>`).join("")}</tr></thead><tbody>${Array.from({length:o.rows||4},(_,r)=>`<tr class="${r===1?"sel":""}">${o.cols.map((c,i)=>`<td class="${fr.includes(c)?"fr":""}">${o.data&&o.data[r]&&o.data[r][i]!==undefined&&o.data[r][i]!==0?esc(o.data[r][i]):`<i style="width:${40+((r*7+i*13)%50)}%"></i>`}</td>`).join("")}</tr>`).join("")}</tbody></table>`:"";
  const form=o.form?`<div class="fm">${o.form.map(f=>`<div><span>${esc(f)}</span><i></i></div>`).join("")}</div>`:"";
  const dr=o.drawer?`<div class="dr">${o.drawer.map(h=>`<h6>${esc(h)}</h6><i style="width:90%"></i><i style="width:65%"></i>`).join("")}</div>`:"";
  return `<div class="mk" aria-hidden="true"><div class="tb"><b>${esc(o.ref)}</b><span>${esc(NAME[o.ref]||o.ref)}</span></div>${cmd}${tabs}<div class="bd${o.drawer?"":" nd"}"><div>${grid}${form}</div>${dr}</div></div><div class="mkc">Example screen. The data is not real.</div>`;
}
```

**Code (verbatim, lines 906–921 of prototype/ui/index.html), the array start and its first entry:**
```javascript
const HELP=[
 {id:"flow",t:"Workflow from start to finish",refs:[],mock:null,body:`
  <p>VoucherFlow prepares entries from client files. It checks each entry. Then it posts the entry to TallyPrime, or it writes a file for Tally or Zoho Books. Every step goes into the audit trail.</p>
  <h3>Do the work in this sequence</h3><ol>
  <li>Open or create the client workspace in <span class="ref">C1</span>.</li>
  <li>Connect TallyPrime in <span class="ref">S2</span>. Fetch the ledger list.</li>
  <li>Import the files in <span class="ref">C2</span>: sales register, purchase register, GSTR-2B JSON and bank statements.</li>
  <li>Map the GST ledgers in <span class="ref">C3</span>.</li>
  <li>Review and post sales in <span class="ref">P1</span> and purchases in <span class="ref">P2</span>.</li>
  <li>Reconcile purchases with GSTR-2B in <span class="ref">P3</span>.</li>
  <li>Classify and post bank rows in <span class="ref">B1</span> and <span class="ref">B2</span>. Set opening balances in <span class="ref">B3</span>.</li>
  <li>Send open questions to the client from <span class="ref">Q1</span>.</li>
  <li>Approve or reject the rule proposals in <span class="ref">L2</span>.</li>
  <li>Export the reports in <span class="ref">R1</span> to <span class="ref">R10</span>.</li></ol>
  <h3>Keys</h3><ul><li><b>Ctrl+K</b>: go to a screen by name or code.</li><li><b>F1</b>: open the help for the screen that you use.</li><li><b>Arrow keys</b>: move between rows in a grid. <b>Space</b>: select the row.</li></ul>
  <div class="warn">VoucherFlow does not post an entry that fails a check. Do not change the workspace file outside VoucherFlow. The audit chain shows such a change as a break.</div>`},
```

**Code (verbatim, lines 1093–1102 of prototype/ui/index.html), helpFor and H1:**
```javascript
function helpFor(ref){const h=HELP.find(x=>x.refs.includes(ref));return h?h.id:"flow";}
SCREENS.H1=async v=>{
  v.className="main page";let cur=CTX.help||"flow";
  v.innerHTML=head("H1","How to use VoucherFlow","Press F1 on any screen to open its help.")+`<div class="pagebody"><div class="hl"><nav aria-label="Help topics">${HELP.map(h=>`<button data-h="${h.id}">${esc(h.t)}</button>`).join("")}</nav><article id="hart" tabindex="-1"></article></div></div>`;
  const show=id=>{cur=id;CTX.help=id;const h=HELP.find(x=>x.id===id)||HELP[0];
    v.querySelectorAll("[data-h]").forEach(b=>b.setAttribute("aria-current",b.dataset.h===h.id));
    $("#hart").innerHTML=`<h2>${esc(h.t)}</h2>${h.refs.length?`<p>${h.refs.map(r=>`<a href="#" data-go="${r}" class="ref" style="text-decoration:none;color:inherit">${r}</a>`).join("")}</p>`:""}${h.mock?mk(h.mock):""}${h.body}`;
    $("#hart").querySelectorAll("[data-go]").forEach(a=>a.onclick=e=>{e.preventDefault();go(a.dataset.go);});};
  v.querySelectorAll("[data-h]").forEach(b=>b.onclick=()=>show(b.dataset.h));show(cur);
};
```

**How it works, part by part:**
1. Structure of one entry: `{id:"flow",t:"Workflow from start to finish",refs:[],mock:null,body:`…`}`. `id` is the key, `t` the title shown in the topic list, `refs` the screen codes this topic documents (empty for general topics), `mock` the data for the sample picture (or `null`), `body` the help text as an HTML template string. The array holds one such entry for each topic (lines 907–1092); the others differ only in their text.
2. The wording follows ASD-STE100 (short sentences, one instruction per step), as the comment at line 896 says. Screen codes in the body use `<span class="ref">C1</span>`, which CSS draws as a small stamp.
3. `mk(o)` — builds the picture from optional lists: `o.cmd` (buttons, with `o.hl` highlighted), `o.tabs`, `o.cols` and `o.rows` (a table of placeholder rows, `Array.from({length:o.rows||4},(_,r)=>…)` makes N rows; `_` means "unused argument"), `o.form` (labels with empty boxes), `o.drawer` (side headings). Each part is `o.x?…:""`, so a missing list draws nothing. `aria-hidden="true"` hides the picture from screen readers, and the caption says it is an example.
4. `function helpFor(ref){const h=HELP.find(x=>x.refs.includes(ref));return h?h.id:"flow";}` — `find` returns the first entry that matches, or `undefined`.
5. `SCREENS.H1` — draws topic buttons from `HELP.map(…)` and a `<article id="hart">`. `show(id)` stores `CTX.help`, marks the chosen button with `aria-current`, and writes title, screen links and body. The `[data-go]` links inside call `go()`, so a help page can jump to a screen.
6. The F1 key handler (line 1393) sets `CTX.help=helpFor(CUR)` and opens H1.

**To change it safely:**
- Add a topic by adding one object with the right `refs`; no other code changes. Keep `body` free of unescaped user data: it is trusted markup.
- A `mock.ref` must be a valid `NAME` key or the title falls back to the code.

### prototype/ui/index.html: addQuery and SCREENS.Q1, Query register (lines 1104–1124)

**Purpose:** `// raise questions for the client from any screen, record the replies, and turn a reply into a ledger`

**Flow:**
```
addQuery(source,ref,date,amount,text) ──► dialog with editable text ──► POST query/add ──► toast "Added to Q1"
Q1: GET /api/queries ──► tabs Open / Answered / Closed / All ──► Grid (no totals)
   select ──► drawer: text, who/when, client reply box, suggested ledgers from the reply (bank rows) ──► [Apply] ──► POST query/apply
   [Export R5] ──► xlsx to send    [Export for client (.vfq)] ──► file the client fills; import the reply in C2
```

**Code (verbatim, lines 1161–1181 of ui/index.html):**
```javascript
async function addQuery(source,ref,dt,amt,text){
  const x=await dlg("Add to query register",`<div class="f"><label>Query to the client</label><textarea data-f="t">${esc(text)}</textarea></div>`,[["Cancel",null],["Add","a",1]]);
  if(x&&await run(()=>api("/api/query/add",{source,ref_id:ref,txn_date:dt,amount:amt,text:x.form.t}),"Added to Q1"))refresh();
}
SCREENS.Q1=async v=>{
  const Q=await api("/api/queries");let tab=CTX.tabQ1||"open";
  workLayout(v,"Q1","Query register","Questions for the client, raised from any screen. Export R5 to send.",`<button class="btn pri" id="nq">New query</button><button class="btn" id="x5">Export R5</button><button class="btn" id="xq">Export for client (.vfq)</button>`,
    tabsHtml([["open","Open",Q.filter(q=>q.status==="open").length],["answered","Answered",Q.filter(q=>q.status==="answered").length],["closed","Closed",Q.filter(q=>q.status==="closed").length],["all","All",Q.length]],tab));
  const g=Grid(v.querySelector("#gh"),{key:"id",totals:false,cols:[
    {k:"id",h:"Q#",min:44,ideal:44,frz:"L",cls:"rn"},{k:"source",h:"From",min:56,ideal:56,frz:"L",cls:"mono"},{k:"txn_date",h:"Date",min:86,ideal:86,cls:"mono",v:r=>dmy(r.txn_date)},
    {k:"text",h:"Query",min:240,ideal:480,flex:4,title:r=>r.text},{k:"amount",h:"Amount",min:104,ideal:110,num:1,v:r=>r.amount?inr(r.amount):""},{k:"reply",h:"Client reply",min:140,ideal:220,flex:2,prio:4,title:r=>r.reply},{k:"status",h:"Status",min:84,ideal:84,frz:"R",v:r=>`<span class="chip ${r.status==="open"?"open":r.status==="answered"?"diff":"ok"}">${esc(r.status)}</span>`}],
    onSelect:r=>{const d=$("#drawer");if(!r){d.innerHTML='<div class="empty">No queries here.</div>';return;}
      d.innerHTML=`<h5>Query Q${r.id}</h5><div class="box">${esc(r.text)}</div><div class="kv" style="margin-top:8px"><span>Raised</span><span>${esc(r.ts)} · ${esc(r.actor)}</span><span>From</span><span>${esc(r.source)} · record ${r.ref_id}</span></div>
      <h5>Client reply</h5><div class="f"><textarea id="rp">${esc(r.reply)}</textarea></div>${r.reply&&["B1","B2"].includes(r.source)&&r.status!=="closed"?(()=>{const sg=JSON.parse(r.suggest||"[]");return `<h5>Ledger from the reply</h5><p class="why">${sg.length?"Suggested from the client's words. Change it if it is wrong.":"No suggestion: type the ledger."}</p><div class="acts">${sg.map(x=>`<button class="btn" data-sg="${esc(x.name)}" title="${esc(x.group+" · "+x.source)}">${esc(x.name)}</button>`).join("")}</div><div class="acts"><input class="w" id="qL" list="ledl" value="${esc(sg[0]?sg[0].name:"")}"><button class="btn pri" id="qAp">Apply to the bank row${r.source==="B2"?"s":""}</button></div>${ledgerList()}`;})():""}<div class="acts"><select id="qs">${["open","answered","closed"].map(s=>`<option${s===r.status?" selected":""}>${s}</option>`).join("")}</select><button class="btn pri" id="qsv">Save</button></div>`;
      d.querySelectorAll("[data-sg]").forEach(b=>b.onclick=()=>$("#qL").value=b.dataset.sg);
      const qa=$("#qAp");if(qa)qa.onclick=async()=>{if(await run(()=>api("/api/query/apply",{id:r.id,ledger:$("#qL").value}),x=>`${x.updated} row(s) set; query closed`)){CTX.tabQ1=tab;await refresh();go("Q1");}};
      $("#qsv").onclick=async()=>{if(await run(()=>api("/api/query/set",{id:r.id,status:$("#qs").value,reply:$("#rp").value}),"Saved")){CTX.tabQ1=tab;await refresh();go("Q1");}};}});
  const filt=t=>Q.filter(q=>t==="all"||q.status===t);g.set(filt(tab));
  wireTabs(v,t=>{tab=t;CTX.tabQ1=t;v.querySelectorAll(".strip button").forEach(b=>b.setAttribute("aria-selected",b.dataset.tab===t));g.set(filt(t));});
  $("#nq").onclick=()=>addQuery("Q1",0,"",0,"").then(()=>go("Q1"));$("#x5").onclick=()=>dl("R5");$("#xq").onclick=()=>dlPath("/api/queries/vfq","Query file saved. Send it to the client. Import the reply file in C2.");
};
```

**How it works, part by part:**
1. `addQuery(source,ref,dt,amt,text)` — used by P1, P2, B1, B2: it opens a dialog (a `<textarea data-f="t">` with prefilled text) and posts `{source,ref_id,txn_date,amount,text}`. `if(x&&await run(…))refresh();` runs `refresh()` only when both the dialog and the call succeeded.
2. `workLayout(v,"Q1",…)` with `Grid(…{totals:false,…})` — the standard frame; the totals row is switched off for text rows.
3. The drawer shows the query, who raised it and when, and a `<textarea id="rp">` for the client's reply. For a bank-sourced query that has a reply (`["B1","B2"].includes(r.source)`), `JSON.parse(r.suggest||"[]")` turns the server's stored suggestions into an array; each is a button (`data-sg`) that copies a ledger name into `#qL`.
4. `d.querySelectorAll("[data-sg]").forEach(b=>b.onclick=()=>$("#qL").value=b.dataset.sg);` — click a suggestion to fill the ledger box; the user may override it by typing.
5. `#qAp` Apply — `api("/api/query/apply",{id,ledger})` sets that ledger on the query's rows and closes the query: the client's explanation drives the classification.
6. `#qsv` Save — saves status and reply.
7. `CTX.tabQ1=tab;await refresh();go("Q1");` — keep the tab across a redraw.
8. `#x5` exports R5 as XLSX with `dl("R5")`; `#xq` downloads the `.vfq` file via `dlPath("/api/queries/vfq",…)`. The client's reply file is imported in C2 (its `accept` list includes `.vfq`).

**To change it safely:**
- Statuses `open`, `answered`, `closed` are shared with Rust. A new status needs a tab and a count.

### prototype/ui/index.html: SCREENS.L1, Rules (lines 1126–1140)

**Purpose:** `// write, test, switch and share a client's classification rules`

**Flow:**
```
GET /api/rules ──► form (keywords, ledger, voucher type, direction) + table of rules with hit counts
[Test] ──► POST rule/test ──► "Hits N rows; M already in a different ledger"
[Save rule] ──► POST rule/save ──► code (e.g. U0001) ──► re-classify unposted rows
row buttons: switch on/off · edit (fill the form) · share as a global rule (L5)
```

**Code (verbatim, lines 1126–1128 of prototype/ui/index.html), the start:**
```javascript
SCREENS.L1=async v=>{
  v.className="main page";const d=await api("/api/rules");
  v.innerHTML=head("L1","Rules","Client rules apply first, lowest priority number first. Keywords of four characters or fewer match whole words only, so ATM never matches TREATMENT.")+`<div class="pagebody">
```

**Code (verbatim, lines 1135–1140 of prototype/ui/index.html), the handlers:**
```javascript
  $("#rt").onclick=async()=>{const r=await run(()=>api("/api/rule/test",body()));if(r)$("#rtest").innerHTML=`<div class="msg${r.disagree?" warn":""}">Hits ${r.hits} row(s)${r.disagree?`; ${r.disagree} already sit in a different ledger`:""}.${r.sample.length?`<br>${r.sample.map(s=>`${dmy(s.txn_date)} · ${esc(s.narr)} · ${esc(s.ledger)}`).join("<br>")}`:""}</div>`;};
  $("#rs").onclick=async()=>{if(await run(()=>api("/api/rule/save",body()),r=>`Saved as ${r.code}; ${r.reclassified} row(s) re-classified`)){await refresh();go("L1");}};
  v.querySelectorAll("[data-t]").forEach(b=>b.onclick=async()=>{if(await run(()=>api("/api/rule/toggle",{id:+b.dataset.t}),r=>`${r.reclassified} row(s) re-classified`)){await refresh();go("L1");}});
  v.querySelectorAll("[data-sh]").forEach(b=>b.onclick=()=>run(()=>api("/api/global/share",{id:+b.dataset.sh}),r=>r.created?`Shared as global rule G${r.id}. Clients use it after switching global rules on (L5).`:`Global rule G${r.id} already has these keywords`));
  v.querySelectorAll("[data-e]").forEach(b=>b.onclick=()=>{const r=d.rules.find(x=>x.id===+b.dataset.e);$("#rid").value=r.id;$("#rp").value=r.pattern;$("#rl").value=r.ledger;$("#rv").value=r.vtype;$("#rd").value=r.direction;$("#rpr").value=r.priority;$("#rp").focus();});
};
```

The form and table templates are lines 1129–1134.

**How it works, part by part:**
1. `<input type="hidden" id="rid">` — an invisible field holding the rule id while editing; `body()` reads it with `+$("#rid").value||0`, where 0 means a new rule.
2. The sub-title says keywords of four characters or fewer match whole words only, so `ATM` never matches `TREATMENT`. The rule engine is in Rust; this screen only states it.
3. `#rt` Test — shows hits and disagreements before saving; `#rs` Save — the toast shows the code the server gave (`Saved as U0001; N row(s) re-classified`).
4. `[data-t]` toggles a rule on or off; `[data-sh]` shares a client rule as a global rule (`/api/global/share`) and says whether it was created or already existed; `[data-e]` copies a rule into the form with `d.rules.find(x=>x.id===+b.dataset.e)`.

**To change it safely:**
- The form fields mirror L5's; change both together.

### prototype/ui/index.html: SCREENS.L2, Proposals (lines 1141–1155)

**Purpose:** `// let a person approve or reject what the learner proposes, one by one or in bulk`

**Flow:**
```
GET /api/rules (proposals) + /api/split_rules ──► split-rule section · bulk section · one block per proposal
[Find proposals for Suspense] ──► POST proposals/mine ──► "N proposal(s) found"
tick proposals (or "all open") ──► [Approve] / [Reject] with data-b ──► POST proposals/bulk {ids, action} ──► decided / skipped / re-classified
single proposal buttons ──► POST proposal/decide
```

**Code (verbatim, lines 1141–1142 of prototype/ui/index.html), the start:**
```javascript
SCREENS.L2=async v=>{
  v.className="main page";const d=await api("/api/rules");const P=d.proposals;const SR=await api("/api/split_rules").catch(()=>[]);
```

**Code (verbatim, lines 1149–1155 of prototype/ui/index.html), the handlers:**
```javascript
  v.querySelectorAll("[data-sr]").forEach(b=>b.onclick=async()=>{if(await run(()=>api("/api/split_rules/decide",{id:+b.dataset.sr,approve:b.dataset.ap==="1"}),r=>`Done; split applied to ${r.applied} row(s)`)){await refresh();go("L2");}});
  $("#mine").onclick=async()=>{if(await run(()=>api("/api/proposals/mine",{}),r=>`${r.made} proposal(s) found`)){await refresh();go("L2");}};
  $("#pall").onchange=e=>v.querySelectorAll(".pk").forEach(x=>x.checked=e.target.checked);
  v.querySelectorAll("[data-b]").forEach(b=>b.onclick=async()=>{const ids=[...v.querySelectorAll(".pk:checked")].map(x=>+x.value);if(!ids.length){toast("Tick proposals first",1);return;}
    if(await run(()=>api("/api/proposals/bulk",{ids,action:b.dataset.b}),r=>`${r.decided} decided${r.skipped.length?`, ${r.skipped.length} skipped`:""}; ${r.reclassified} row(s) re-classified`)){await refresh();go("L2");}});
  v.querySelectorAll("[data-a]").forEach(b=>b.onclick=async()=>{if(await run(()=>api("/api/proposal/decide",{id:+b.dataset.id,action:b.dataset.a}),r=>`Done; ${r.reclassified} row(s) re-classified`)){await refresh();go("L2");}});
};
```

**How it works, part by part:**
1. `const SR=await api("/api/split_rules").catch(()=>[]);` — split rules are optional, so a failure becomes an empty list.
2. `const OP=P.filter(p=>p.status==="open");` — only open proposals count in the bulk text.
3. `#mine` — "Find proposals for Suspense" looks at Suspense groups and creates proposals; `origin` text on each proposal says it was found rather than learned.
4. `#pall` — the "all open" checkbox ticks every `.pk` box: `v.querySelectorAll(".pk").forEach(x=>x.checked=e.target.checked)`.
5. `[data-b]` — one handler for the bulk buttons. `[...v.querySelectorAll(".pk:checked")].map(x=>+x.value)` collects ticked proposal ids; the CSS selector `:checked` matches ticked boxes. The message reports decided, skipped and re-classified counts.
6. `[data-a]` — a single proposal; `[data-sr]` a split-rule decision with `approve:b.dataset.ap==="1"`. **Nothing is learned until a person approves here.**

**To change it safely:**
- Bulk and single paths call different routes; test both after a change.

### prototype/ui/index.html: SCREENS.L3, Rule library (lines 1156–1161)

**Purpose:** `// switch the built-in library of common bank narrations on or off for this client`

**Flow:**
```
GET /api/rules ──► library_on? ──► Off/On switch ──► POST settings {library} ──► re-classify ──► redraw
table of library rules (read only)
```

**Code (verbatim, lines 1213–1218 of ui/index.html):**
```javascript
SCREENS.L3=async v=>{
  v.className="main page";const d=await api("/api/rules");
  v.innerHTML=head("L3","Rule library","Common bank narrations. Off by default: switch on per client after reading the list.")+`<div class="pagebody"><section class="sec"><div><h2>For this client</h2><div class="lead">The library applies after client rules and memory, and before Suspense.</div></div><div><div class="seg" id="lib"><button data-v="off" aria-pressed="${!d.library_on}">Off</button><button data-v="on" aria-pressed="${d.library_on}">On</button></div></div></section>
  <section class="sec" style="grid-template-columns:1fr;max-width:none"><table class="plain"><thead><tr><th>Keywords</th><th>Ledger</th><th>Voucher</th><th>Direction</th></tr></thead><tbody>${d.library.map(r=>`<tr><td style="font-family:var(--f-num)">${esc(r.pattern)}</td><td>${esc(r.ledger)}</td><td>${esc(r.vtype)}</td><td>${esc(r.direction)}</td></tr>`).join("")}</tbody></table></section></div>`;
  $("#lib").onclick=async e=>{const b=e.target.closest("button");if(b&&await run(()=>api("/api/settings",{library_rules:b.dataset.v}),"Library "+b.dataset.v)){await refresh();go("L3");}};
};
```

**How it works, part by part:**
1. `d.library_on` sets which side of the `seg` switch is pressed, the same pattern as the L5 switch.
2. The library applies after client rules and memory and before Suspense, as the lead text says. It is off by default and switched on per client after reading the list.
3. The remaining lines draw the library table and wire `#lib` to save the setting (`library_rules`) and call `/api/bank/reclassify`.

**To change it safely:**
- The library list lives in Rust; this screen only displays it.

### prototype/ui/index.html: SCREENS.S1, GST portal (lines 1163–1168 and 1190–1210)

**Purpose:** `// choose how GSTR-2B and GSTR-1 files reach the app, with an office switch for the automated session`

**Flow:**
```
GET /api/route ──► office switch (needs written-permission reference) ──► route for this client: Manual | GSP API | Automated portal session
manual ► steps to download and import     api ► record the permitted date range     browser ► form ► portalRun(…) opens a guided session
```

**Code (verbatim, lines 1163–1168 of prototype/ui/index.html), the start:**
```javascript
SCREENS.S1=async v=>{
  v.className="main page";
  const R=await api("/api/route");const o=R.office||{},rt=R.route||"manual",open=!!S.meta;
  const RL={manual:"Manual download",api:"GSP API",browser:"Automated portal session"};
  const fyM=()=>{const f=(S.meta&&S.meta.fy)||"2026-27",y=+f.slice(0,4);return [4,5,6,7,8,9,10,11,12,1,2,3].map(m=>`${m<4?y+1:y}-${String(m).padStart(2,"0")}`);};
  const mName=m=>new Date(m+"-01T00:00:00").toLocaleString("en-IN",{month:"short",year:"numeric"});
```

**Code (verbatim, lines 1190–1210 of prototype/ui/index.html), route handlers and the session form:**
```javascript
  v.querySelectorAll("#rseg button").forEach(b=>b.onclick=async()=>{const r=b.dataset.r;if(r===rt)return;
    if(r==="api"){const x=await dlg("GSP API route",`<p>Record the date up to which the client allows API access on the portal (from today, at most ${R.max_api_days} days).</p><div class="f"><label>API access allowed up to</label><input type="date" data-f="d" value="${esc(R.api_until||"")}"></div>`,[["Cancel",null],["Save","ok",1]]);
      if(!x)return;if(await run(()=>api("/api/route/client",{route:"api",api_until:x.form.d}),"Route: GSP API"))go("S1");return;}
    if(await run(()=>api("/api/route/client",{route:r}),"Route: "+RL[r]))go("S1");});
  const rb=$("#rbody");
  if(rt==="manual")rb.innerHTML=`<ol style="font-size:12.5px;line-height:1.8;margin:0;padding-left:18px"><li>Sign in at the GST portal in your own browser.</li><li>Returns dashboard → GSTR-2B → Download JSON (or GSTR-1 → Download JSON).</li><li>Drop the file in C2. VoucherFlow reads the period and stores the file hash.</li></ol>`;
  else if(rt==="api")rb.innerHTML=`<div class="box">API access recorded up to <b>${esc(dmy(R.api_until))||"(not set)"}</b>. This build has no GSP adapter. Until one is added, download the files by hand and import them in C2.</div>`;
  else{
    const M=fyM();
    rb.innerHTML=`<div class="form">
      <div class="f"><label>Portal user name (client's)</label><input id="pu" value="${esc(R.portal_user||"")}" autocomplete="off"></div>
      <div class="f"><label>Password</label><input id="pp" type="password" autocomplete="off" placeholder="used for this session only, not stored"></div>
      <div class="f full"><label>Returns</label><div><label style="margin-right:16px"><input type="checkbox" id="r2b" checked style="width:auto"> GSTR-2B</label><label><input type="checkbox" id="r1" style="width:auto"> GSTR-1</label></div></div>
      <div class="f full"><label>Months (FY ${esc((S.meta&&S.meta.fy)||"")})</label><div style="display:flex;flex-wrap:wrap;gap:4px 14px">${M.map(m=>`<label style="white-space:nowrap"><input type="checkbox" class="pm" value="${m}" style="width:auto"> ${mName(m)}</label>`).join("")}</div></div>
      <div class="f full row"><button class="btn pri" id="pgo">Start portal session</button><button class="btn" id="pchk">Check portal access</button>${(R.waiting||[]).length?`<button class="btn" id="pcol">Import downloaded files (${R.waiting.length})</button>`:""}</div></div>
      <p style="font-size:12px;color:var(--ink2);margin-top:8px">A Chrome or Edge window opens with a fresh profile and closes at the end. You type the captcha (and an OTP if the portal asks) in VoucherFlow. VoucherFlow does not read or solve captchas. Downloaded files wait in the portal inbox until you import them.</p>`;
    $("#pgo").onclick=()=>portalRun({user:$("#pu").value,password:$("#pp").value,returns:[...($("#r2b").checked?["GSTR2B"]:[]),...($("#r1").checked?["GSTR1"]:[])],months:[...v.querySelectorAll(".pm:checked")].map(x=>x.value)});
    $("#pchk").onclick=()=>portalRun({mode:"check"});
    if($("#pcol"))$("#pcol").onclick=portalCollect;
  }
};
```

**How it works, part by part:**
1. `const o=R.office||{},rt=R.route||"manual",open=!!S.meta;` — `!!` turns any value into true or false: a client is open or not.
2. `const fyM=()=>{…return [4,5,…,3].map(m=>`${m<4?y+1:y}-${String(m).padStart(2,"0")}`);};` — the twelve months of the financial year as `YYYY-MM`: April to December use the first year, January to March the next. `+f.slice(0,4)` takes the first four characters of `"2026-27"` as a number.
3. The route buttons are drawn from `R.routes.map(k=>…)`; the automated one is `disabled` while the office switch is off.
4. `#rseg` handler (lines 1190–1193) — choosing `api` first asks for the date up to which access is permitted; others save at once with `/api/route/client`.
5. `if(rt==="manual")… else if(rt==="api")… else{…}` — three screens bodies; the last builds the portal form (user, password, returns, months). The password is **not stored** (placeholder says so).
6. `#pgo` calls `portalRun({user,password,returns:[...(cond?["GSTR2B"]:[]),…],months:…})` — spread with a conditional array builds the list of ticked returns.

**To change it safely:**
- The office switch is a compliance control; its dialog (lines 1180–1189, not quoted) records an acknowledgement and a permission reference. Do not remove those fields.

### prototype/ui/index.html: portalCollect and portalRun (lines 1211–1237)

**Purpose:** `// run the guided portal session in a dialog, ask the user for captcha or OTP, then import the downloaded files`

**Flow:**
```
portalRun(body) ──► POST portal/start ──► dialog ──► loop every 0.7 s:
     GET portal/session ──► show state + log ──► waiting captcha/OTP? show picture/box ──► [Send] POST portal/answer
     state done / failed / blocked / stopped ──► stop loop ──► (done with files) [Import downloaded files] ──► portalCollect()
portalCollect ──► POST portal/collect ──► list of imported batches ──► go S1
```

**Code (verbatim, lines 1301–1327 of ui/index.html):**
```javascript
async function portalCollect(){const r=await run(()=>api("/api/portal/collect",{}));if(!r)return;
  const L=r.imported.map(x=>`<li>${esc(x.file)}: ${x.error?esc(x.error):x.result.duplicate?"already imported earlier":`batch #${x.result.batch} · ${esc(x.result.kind)} · ${x.result.rows} rows`}</li>`).join("");
  await dlg("Downloaded files imported",L?`<ul>${L}</ul><p>Each batch is marked 'Automated session' in R6.</p>`:"<p>No files were waiting.</p>");await refresh();go("S1");}
async function portalRun(body){
  if(!await run(()=>api("/api/portal/start",body)))return;
  const w=document.createElement("div");w.className="scrim";
  w.innerHTML=`<div class="dlg" role="dialog" aria-modal="true" aria-label="Portal session"><h3>Portal session</h3><div class="in"><p id="pst" style="font-weight:600"></p><div id="pask"></div><pre id="plog" style="max-height:180px;overflow:auto;font-size:11px;background:var(--surface);border:1px solid var(--line);padding:6px;white-space:pre-wrap"></pre></div><div class="ft"><button class="btn" id="pstop">Stop</button></div></div>`;
  document.body.appendChild(w);let asked="",fin=false;
  const STL={starting:"Starting",opening:"Opening the portal",waiting_captcha:"Waiting for you: captcha",waiting_otp:"Waiting for you: OTP",signing_in:"Signing in",signed_in:"Signed in",navigating:"Working on the portal",downloading:"Downloading",done:"Finished",failed:"Stopped with a problem",blocked:"Refused by the portal",stopped:"Stopped"};
  w.querySelector("#pstop").onclick=async()=>{if(fin){w.remove();go("S1");return;}await run(()=>api("/api/portal/stop",{}),"Stopping the session");};
  while(document.body.contains(w)){
    let R;try{R=(await api("/api/portal/session")).session;}catch(e){break;}
    w.querySelector("#pst").textContent=`${STL[R.state]||R.state}${R.message?": "+R.message:""}`;
    w.querySelector("#plog").textContent=(R.log||[]).join("\n");
    const key=R.state+(R.captcha||"").slice(-24);
    if((R.state==="waiting_captcha"||R.state==="waiting_otp")&&asked!==key){asked=key;
      w.querySelector("#pask").innerHTML=`${R.captcha&&R.state==="waiting_captcha"?`<img alt="Captcha from the portal" src="data:image/png;base64,${R.captcha}" style="display:block;margin:6px 0;border:1px solid var(--line);image-rendering:pixelated;min-width:180px">`:""}
        <div class="row" style="display:flex;gap:6px"><input id="pans" autocomplete="off" placeholder="${R.state==="waiting_otp"?"OTP":"characters in the picture"}" style="max-width:220px"><button class="btn pri" id="psend">Send</button></div>`;
      const send=async()=>{const t=w.querySelector("#pans").value;if(await run(()=>api("/api/portal/answer",{text:t}))){w.querySelector("#pask").innerHTML="";}};
      w.querySelector("#psend").onclick=send;w.querySelector("#pans").onkeydown=e=>{if(e.key==="Enter")send();};w.querySelector("#pans").focus();}
    if(!R.state.startsWith("waiting"))w.querySelector("#pask").innerHTML="";
    if(["done","failed","blocked","stopped"].includes(R.state)){fin=true;w.querySelector("#pstop").textContent="Close";
      if(R.state==="done"&&(R.files||[]).length&&!w.querySelector("#pimp")){const b=document.createElement("button");b.className="btn pri";b.id="pimp";b.textContent="Import downloaded files";b.onclick=()=>{w.remove();portalCollect();};w.querySelector(".ft").appendChild(b);}
      break;}
    await new Promise(r=>setTimeout(r,700));
  }
}
```

**How it works, part by part:**
1. `portalCollect` — imports the files the session downloaded and shows one line per file: error, "already imported earlier", or batch number, kind and rows.
2. `portalRun` builds its own dialog by hand (not `dlg()`) because it must stay open and update. `document.body.contains(w)` is true while the dialog is still on the page.
3. `while(document.body.contains(w)){…}` — a polling loop. `await new Promise(r=>setTimeout(r,700));` is a pause of 700 ms: a Promise that resolves after a timer, so `await` waits.
4. `let R;try{R=(await api("/api/portal/session")).session;}catch(e){break;}` — read the state, or leave the loop on error.
5. `const key=R.state+(R.captcha||"").slice(-24);if(…&&asked!==key){asked=key;…}` — shows the question once per new captcha, so typing is not wiped by the next poll.
6. `src="data:image/png;base64,${R.captcha}"` — the captcha picture arrives as base64 text and is shown without a file. The user types the characters; `#psend` posts `{text}`. The app never answers a captcha itself.
7. `["done","failed","blocked","stopped"].includes(R.state)` — the end states. A Close button replaces Stop, and on `done` an Import button is added.

**To change it safely:**
- The state names (`waiting_captcha`, `waiting_otp`, …) are defined by the Rust session; keep the `STL` label table in step.

### prototype/ui/index.html: SCREENS.S2, Tally connection (lines 1238–1257)

**Purpose:** `// set where TallyPrime listens, test the link, fetch the ledger list and set matching tolerances`

**Flow:**
```
form: host, port, company, encoding ──► [Save] POST settings
[Test connection] ──► POST tally/test ──► ok? list companies : red message ──► CTX.tally ──► chrome()
[Fetch ledger list] ──► POST tally/ledgers ──► refresh ──► loadLedgers
[Create party masters] ──► dialog ──► POST (customers and suppliers as ledgers under Sundry Debtors / Creditors)
tolerances (value in paise, date window) used by P3      [Verify with Tally] ──► readBack()
```

**Code (verbatim, lines 1238–1240 of prototype/ui/index.html), the start:**
```javascript
SCREENS.S2=async v=>{
  v.className="main page";const m=S.meta;
  v.innerHTML=head("S2","Tally connection","TallyPrime's HTTP server on this PC or the office network")+`<div class="pagebody">
```

**Code (verbatim, lines 1246–1257 of prototype/ui/index.html), the handlers:**
```javascript
  <section class="sec"><div><h2>Matching tolerances</h2><div class="lead">Used by P3.</div></div><div class="form"><div class="f"><label>Value tolerance (paise)</label><input id="tv" value="${esc(m.tol_value)}" inputmode="numeric"></div><div class="f"><label>Date window (days)</label><input id="td" value="${esc(m.tol_days)}" inputmode="numeric"></div><div class="f"><button class="btn" id="tsv">Save tolerances</button></div></div></section>
  <section class="sec"><div><h2>How posting behaves</h2></div><ul class="ctl"><li><b>One</b>Each voucher goes in its own request, so each gets its own answer in R7.</li><li><b>Twice</b>A voucher with the same idempotency key already posted is not sent again.</li><li><b>Silent</b>No answer: the record is marked unknown. Check the Day Book and resolve it in R7 before posting again.</li><li><b>Offline</b>Tally not reachable: the vouchers are written to an XML file in the outbox and recorded as exported.</li></ul></section></div>`;
  $("#pm").onclick=async()=>{const ok=await dlg("Create party masters",`<p>Parties from the sales and purchase registers that are not in the Tally ledger list are created under Sundry Debtors or Sundry Creditors, with GSTIN, state and registration type, bill-wise on. Fetch the ledger list first.</p>`,[["Cancel",null],["Create","y",1]]);if(ok){const r=await run(()=>api("/api/tally/party_masters",{}));if(r)dlg("Party masters",`<p>Sent ${r.sent||0}. Tally created ${r.created}; errors ${r.errors||0}.</p><p>${esc(r.message||"")}</p>`);}};
  $("#rbk2").onclick=()=>readBack();
  $("#ts").onclick=async()=>{if(await run(()=>api("/api/settings",{tally_host:$("#th").value,tally_port:$("#tp").value,tally_company:$("#tc").value,tally_encoding:$("#te").value}),"Saved"))refresh();};
  $("#tsv").onclick=async()=>{if(await run(()=>api("/api/settings",{tol_value:$("#tv").value,tol_days:$("#td").value}),"Saved"))refresh();};
  $("#tt").onclick=async()=>{$("#tres").innerHTML='<div class="msg">Asking Tally…</div>';const r=await run(()=>api("/api/tally/test",{}));if(!r)return;
    if(r.ok){CTX.tally=r.companies.length?"connected":"no company";$("#tres").innerHTML=`<div class="msg">TallyPrime answered. Companies open: ${r.companies.map(esc).join(", ")||"none"}.</div>`;$("#cl").innerHTML=r.companies.map(c=>`<option value="${esc(c)}">`).join("");}
    else{CTX.tally=false;$("#tres").innerHTML=`<div class="msg err">${esc(r.message)}</div>`;}chrome();};
  $("#tl").onclick=async()=>{if(await run(()=>api("/api/tally/ledgers",{}),r=>`${r.n} ledgers fetched`)){await refresh();await loadLedgers();go("S2");}};
  const tx=$("#tx");if(tx)tx.onclick=async()=>{if(await run(()=>api("/api/tally/clear_ledgers",{}),"Cleared")){await refresh();go("S2");}};
};
```

**How it works, part by part:**
1. `#ts` Save — collects four inputs into one settings object. Internet addresses are refused by the server, as the hint says.
2. `#tt` Test — first shows "Asking Tally…", then `if(r.ok){CTX.tally=r.companies.length?"connected":"no company";…}else{CTX.tally=false;…}chrome();` sets the three-state value that `chrome()` shows in the top-bar pill.
3. `r.companies.map(esc).join(", ")||"none"` — `map(esc)` passes each name to `esc`; an empty join gives `""`, so `||"none"` supplies the word.
4. `#tl` Fetch — loads the ledger list. After it, the checker refuses vouchers that name a ledger not in the list.
5. `const tx=$("#tx");if(tx)tx.onclick=…` — wire a button only if it exists on this draw.
6. If Tally does not answer, import the list as XML in C3, and export vouchers as XML from the post dialog.

**To change it safely:**
- `CTX.tally` holds the latest result for the whole session; other screens read it only through `chrome()`.

### prototype/ui/index.html: SCREENS.S3, Zoho connection (lines 1258–1272)

**Purpose:** `// store the Zoho Books settings and secrets, and test the sign-in`

**Flow:**
```
GET /api/secrets ──► form: data centre, organisation id, client id, client secret, refresh token
[Save] ──► POST settings (non-secret) ──► POST zoho/secrets (only boxes the user filled)
[Test connection] ──► POST zoho/test ──► message
```

**Code (verbatim, lines 1258–1262 of prototype/ui/index.html), the start and the first section:**
```javascript
SCREENS.S3=async v=>{
  v.className="main page";const m=S.meta;const sec=await api("/api/secrets").catch(()=>({}));
  v.innerHTML=head("S3","Zoho connection","Zoho Books, through its API or as a journal file")+`<div class="pagebody">
  <section class="sec"><div><h2>How posting works</h2></div><div class="gate">With the connection below filled in, "Export for Zoho" creates each journal in Zoho Books through the API and records Zoho's answer in R7. Without it, VoucherFlow writes a journal file to the outbox. Each ledger must have an account of the same name in Zoho's chart of accounts.</div></section>
  <section class="sec"><div><h2>Connection</h2><div class="lead">Make a self client in the Zoho API console with scope ZohoBooks.fullaccess.all. Paste its client ID, client secret and a refresh token. The secret and the token go to Windows Credential Manager, not to the workspace.</div></div><div class="form">
```

**Code (verbatim, lines 1268–1272 of prototype/ui/index.html), the handlers:**
```javascript
   <div class="f full row"><button class="btn pri" id="zsv">Save</button><button class="btn" id="ztest">Test connection</button></div><div class="full" id="zres"></div></div></section></div>`;
  $("#zsv").onclick=async()=>{const ok=await run(()=>api("/api/settings",{zoho_region:$("#zr").value,zoho_org:$("#zo").value,zoho_client_id:$("#zc").value}));if(!ok)return;
    const sx={};if($("#zs").value)sx.client_secret=$("#zs").value;if($("#zt").value)sx.refresh_token=$("#zt").value;if(Object.keys(sx).length&&!await run(()=>api("/api/zoho/secrets",sx)))return;toast("Saved");await refresh();go("S3");};
  $("#ztest").onclick=async()=>{$("#zres").innerHTML='<div class="msg">Signing in to Zoho…</div>';const r=await api("/api/zoho/test",{}).catch(e=>({error:e.message}));$("#zres").innerHTML=r.error?`<div class="msg err">${esc(r.error)}</div>`:`<div class="msg">Signed in. ${r.accounts} accounts read from the chart of accounts.</div>`;};
};
```

**How it works, part by part:**
1. `const sec=await api("/api/secrets").catch(()=>({}));` — tells whether a secret is stored, never its value. The password boxes show "Stored. Type to replace." or "Not stored".
2. `const sx={};if($("#zs").value)sx.client_secret=…;` — only secrets typed this time are sent, so saving does not wipe a stored one. `Object.keys(sx).length` is the test for "something to send".
3. `if(!ok)return;` after the first call — stops before secrets if the settings failed.
4. `catch(e=>({error:e.message}))` on the test call turns a failure into an object the next line can show.

**To change it safely:**
- Secrets must never be put in templates or `CTX`. Keep sending them only to their own route.

### prototype/ui/index.html: SCREENS.S4, AI corner (lines 1273–1277 and 1294–1300)

**Purpose:** `// control the optional AI help: mode, provider, key, and a preview of what leaves the PC`

**Flow:**
```
mode: Off | Local | Cloud (cloud asks for consent) ──► provider, model, endpoint, key (kept outside the workspace)
preview: text ──► POST ai/preview ──► left "On this PC", right "What would be sent" (masked)
controls list G1…G11 explains the safeguards
```

**Code (verbatim, lines 1273–1275 of prototype/ui/index.html), the start:**
```javascript
SCREENS.S4=async v=>{
  v.className="main page";const m=S.meta;CTX.sec=await api("/api/secrets").catch(()=>({}));
  v.innerHTML=head("S4","AI corner","Optional help with bank narrations and document reading. Off by default for every client.")+`<div class="pagebody">
```

**Code (verbatim, lines 1294–1300 of prototype/ui/index.html), the handlers:**
```javascript
  $("#mode").onclick=async e=>{const b=e.target.closest("button");if(!b)return;
    if(b.dataset.m==="cloud"){const ok=await dlg("Turn on cloud AI for this client",`<p>Masked text (see the preview) may be sent to the provider you choose, for classification suggestions only. Party names and identifiers are replaced by tokens first. You can switch it off at any time.</p>`,[["Cancel",null],["Turn on","y",1]]);if(!ok)return;}
    if(await run(()=>api("/api/settings",{ai_mode:b.dataset.m}),"AI mode: "+b.dataset.m)){await refresh();go("S4");}};
  $("#sv").onclick=async()=>{if(!await run(()=>api("/api/settings",{ai_provider:$("#prov").value,ai_model:$("#mdl").value,ai_endpoint:$("#ep").value})))return;if($("#key").value&&!await run(()=>api("/api/ai/key",{key:$("#key").value})))return;toast("Saved");await refresh();go("S4");};
  $("#kx").onclick=async()=>{if(await run(()=>api("/api/ai/key",{key:""}),"Key removed")){await refresh();go("S4");}};
  $("#pv").onclick=async()=>{const r=await run(()=>api("/api/ai/preview",{text:$("#pin").value}));if(r)$("#pvo").innerHTML=`<div><h4>On this PC</h4>${esc($("#pin").value)}</div><div class="out"><h4>Would be sent</h4>${esc(r.masked).replace(/\[([A-Z]+-\d+)\]/g,'<span class="mask">[$1]</span>')}<br><br><span class="why">${r.counts.map(([k,n])=>`${k} ${n}`).join(" · ")}</span></div>`;};
};
```

**How it works, part by part:**
1. `<div class="${m.ai_mode==="off"?"locked":""}">` — the provider sections get a class that greys them out while AI is off.
2. The Provider list is `["Anthropic (Claude)","OpenAI",…].map(…)`; the key box says whether a key is stored in Windows Credential Manager, not in the workspace.
3. `#mode` — one handler on the switch; `b.dataset.m==="cloud"` first opens a consent dialog, because masked text may then leave the PC.
4. `#pv` Preview — posts the sample text to `/api/ai/preview` and shows the original and the masked version side by side (GSTIN, PAN, account numbers, phones, e-mails and UPI ids replaced by tokens).
5. `#kx` removes the key with `{key:""}`.

**To change it safely:**
- AI only proposes; the confirm step in B1 is what turns a suggestion into a decision. Keep that rule in any new AI button.

### prototype/ui/index.html: SCREENS.S5, Sign-off and backups (lines 1302–1305 and 1314–1322)

**Purpose:** `// record maker-checker sign-off, lock a period, show the recovery key, and take or restore backups`

**Flow:**
```
GET signoffs + backups ──► sections: sign-off · period lock · register · working papers · encryption · snapshots
[Record sign-off] ──► POST signoff (reviewer, period end, scope, lock?) ──► [Set lock] POST lock ──► [Lift the lock] needs a reason
[Show recovery key] ──► dialog (recorded) ──► [Back up now] POST backup/now ──► [restore] POST backup/restore
```

**Code (verbatim, lines 1302–1304 of prototype/ui/index.html), the start:**
```javascript
SCREENS.S5=async v=>{
  v.className="main page";const so=await api("/api/signoffs");const bk=await api("/api/backups");
  v.innerHTML=head("S5","Sign-off & backups","Maker-checker sign-off, period lock, snapshot backups and the working-paper bundle")+`<div class="pagebody">
```

**Code (verbatim, lines 1314–1322 of prototype/ui/index.html), the handlers:**
```javascript
  <section class="sec"><div><h2>Snapshot backups</h2><div class="lead">VoucherFlow takes a copy of the workspace before each posting batch and at each sign-off with a lock. It keeps the last 30. A restore makes a new workspace; the current one does not change.</div></div><div><div class="src">${esc(bk.folder)}</div><div class="acts" style="margin:8px 0"><button class="btn" id="bn">Back up now</button></div><table class="plain"><tbody>${bk.files.slice(0,12).map(f=>`<tr><td>${esc(f.name)}</td><td class="num">${Math.round(f.bytes/1024)} KB</td><td><button class="btn" data-rs="${esc(f.name)}">Restore as a copy</button></td></tr>`).join("")||"<tr><td>No backups yet.</td></tr>"}</tbody></table></div></section></div>`;
  $("#so").onclick=async()=>{if(await run(()=>api("/api/signoff",{reviewer:$("#rv").value,period_to:$("#pe").value,scope:$("#sc").value,lock:$("#lk").checked}),"Sign-off recorded")){await refresh();go("S5");}};
  $("#lset").onclick=async()=>{if(await run(()=>api("/api/lock",{date:$("#ld").value}),"Period locked")){await refresh();go("S5");}};
  if($("#lclr"))$("#lclr").onclick=async()=>{const x=await dlg("Lift the lock",`<div class="f"><label>Why? (recorded in the audit trail)</label><input data-f="n"></div>`,[["Cancel",null],["Lift","y",1]]);if(x&&await run(()=>api("/api/lock",{date:"",note:x.form.n}),"Lock lifted")){await refresh();go("S5");}};
  $("#wp").onclick=()=>dlPath("/api/vfwp","Working papers saved in your Downloads folder");$("#rx").onclick=()=>dlPath("/api/rules/export","Rules saved. Import the file in C2 of another workspace.");
  $("#rkS").onclick=async()=>{const x=await dlg("Show recovery key",`<p>The key opens every workspace on this PC. Do not send it by e-mail or chat. Showing it is recorded in the audit trail.</p><div class="f"><label>Type SHOW to continue</label><input data-f="c" autocomplete="off"></div>`,[["Cancel",null],["Show","y",1]]);if(!x)return;const r=await run(()=>api("/api/key/recovery",{confirm:x.form.c.trim()}));if(r)$("#rkV").innerHTML=`<div class="src" style="margin-top:8px;font-size:15px;letter-spacing:.04em">${esc(r.key)}</div>`;};
  $("#bn").onclick=async()=>{if(await run(()=>api("/api/backup/now",{}),r=>"Backup "+r.file))go("S5");};
  v.querySelectorAll("[data-rs]").forEach(b=>b.onclick=async()=>{const r=await run(()=>api("/api/backup/restore",{name:b.dataset.rs}));if(r){toast("Restored as "+r.file+". Open it in C1.");await refresh();}});
};
```

**How it works, part by part:**
1. The preparer is shown as `S.user` in a disabled input; the reviewer must be a different person (the server enforces it).
2. `lock:$("#lk").checked` — a checkbox's state as true or false.
3. `#lclr` Lift the lock — a dialog asks "Why?" and the reason goes to the audit trail.
4. `#wp` and `#rx` use `dlPath`: an `<a download>` click, which saves a working-paper bundle or a rules file to Downloads.
5. `[data-rs]` — one restore button per snapshot; `b.dataset.rs` is the snapshot name.

**To change it safely:**
- Lock and sign-off are controls. A screen change must not make lifting a lock silent.

### prototype/ui/index.html: reports: dlPath, dl, repInto, REXTRA and the R1–R15 loop (lines 1325–1332, 1343–1344 and 1353–1357)

**Purpose:** `// one function draws every report screen, download buttons save XLSX or PDF, and a table maps report-specific buttons`

**Flow:**
```
for each id in R1…R15: SCREENS[id] = screen ──► header + [Export XLSX] [Export PDF] + REXTRA[id].h (extra buttons)
   ──► repInto(#rb,id) ──► GET /api/report?id= ──► sheets as tables ──► meta line
dl(id) / dlPath(url) ──► hidden <a download href="…&t=TOKEN"> click ──► browser saves the file
```

**Code (verbatim, lines 1415–1422 of ui/index.html):**
```javascript
function dlPath(p,msg){const a=document.createElement("a");a.href=p+(p.includes("?")?"&":"?")+"t="+TOKEN;a.download="";document.body.appendChild(a);a.click();a.remove();toast(msg||"Saved to your Downloads folder");}
function dl(id){const a=document.createElement("a");a.href=`/api/report?id=${id}&fmt=xlsx&t=${TOKEN}`;a.download="";document.body.appendChild(a);a.click();a.remove();toast(id+" exported to your Downloads folder");}
async function repInto(el,id){
  const r=await api("/api/report?id="+id);
  el.innerHTML=r.sheets.map(s=>{const tot=new Map(s.totals);
    return `<h3>${esc(s.title)}</h3><div class="scroll"><table class="plain"><thead><tr>${s.headers.map((h,i)=>`<th class="${s.rows.some(r=>r[i]&&typeof r[i]==="object"&&(r[i].m!==undefined||r[i].n!==undefined))?"num":""}">${esc(h)}</th>`).join("")}</tr></thead><tbody>${s.rows.map(row=>`<tr>${row.map(c=>c===null?"<td></td>":typeof c==="object"?(c.m===undefined&&c.n===undefined?`<td><b>${esc(c.b)}</b></td>`:`<td class="num${c.x?" xdiff":""}">${c.m!==undefined?(c.b||c.x?`<b>${inr(c.m)}</b>`:inr(c.m)):c.n}</td>`):`<td title="${esc(c)}">${esc(/^\d{4}-\d\d-\d\d$/.test(c)?dmy(c):/^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d$/.test(c)?dmy(c.slice(0,10))+c.slice(10):c)}</td>`).join("")}</tr>`).join("")||`<tr><td colspan="${s.headers.length}">No records.</td></tr>`}${s.totals.length&&s.rows.length?`<tr class="t">${s.headers.map((h,i)=>i===0?`<td>Total (${s.rows.length})</td>`:tot.has(i)?`<td class="num">${inr(tot.get(i))}</td>`:"<td></td>").join("")}</tr>`:""}</tbody></table></div>`;}).join("");
  return r;
}
```

**Code (verbatim, lines 1343–1344 of prototype/ui/index.html), the start of REXTRA:**
```javascript
const REXTRA={
 R7:{h:'<button class="btn" id="rbk">Verify with Tally</button>',on:()=>{$("#rbk").onclick=()=>readBack();}},
```

**Code (verbatim, lines 1353–1357 of prototype/ui/index.html), the loop:**
```javascript
["R1","R2","R3","R4","R5","R6","R7","R8","R9","R10","R11","R12","R13","R14","R15"].forEach(id=>{SCREENS[id]=async v=>{
  v.className="main page";
  v.innerHTML=head(id,NAME[id],esc(RDESC[id]))+`<div class="cmd"><button class="btn pri" id="xx">Export XLSX</button><button class="btn" id="xp">Export PDF</button>${REXTRA[id]?REXTRA[id].h:""}${id==="R9"?'<button class="btn" id="vf">Verify chain</button>':""}${id==="R10"?'<button class="btn" id="ob">Opening balances (B3)</button>':""}<span class="why">Arial; 14 pt headings, 12 pt body; client, user, time and audit-chain head on every sheet</span></div><div class="pagebody"><div class="rep"><div id="unk"></div><div class="metaline" id="ml"></div><div id="rb">Loading…</div></div></div>`;
  $("#xx").onclick=()=>dl(id);$("#xp").onclick=()=>dlPath(`/api/report?id=${id}&fmt=pdf`,id+" saved as PDF in your Downloads folder");if(id==="R10")$("#ob").onclick=()=>go("B3");if(REXTRA[id])REXTRA[id].on();
  if(id==="R9")$("#vf").onclick=async()=>{const r=await run(()=>api("/api/audit/verify"));if(r)dlg("Audit chain",r.ok?`<p>Intact: ${r.entries} entries, each hash recomputed from the entry and the one before.</p>`:`<p style="color:var(--open)">Broken at entry ${r.broken_at}. An entry was changed or removed outside VoucherFlow.</p>`);};
```

**How it works, part by part:**
1. `dlPath(p,msg)` — makes an `<a>` element, sets `href` (adding `?t=` or `&t=` plus the token, because a download link cannot send the header), sets `download=""`, clicks it, and removes it. The server checks the query token for these file routes.
2. `dl(id)` — the same for `/api/report?id=…&fmt=xlsx`.
3. `repInto(el,id)` — fetches the report. `r.sheets` is an array of `{title,headers,rows,totals}`; each becomes a heading and a `<table class="plain">`. A column gets class `num` when some cell is an object with `m` or `n`. It returns `r` so callers can use `r.meta`.
4. `RDESC` — an object of one-line descriptions keyed by report code. `REXTRA` — an object of `{h:buttons html, on:function}` for reports that need extra buttons: R7 Verify with Tally, R11 GSTR-1 JSON download, R12 enter filed 3B, R13 vendor letters, R14 flags and transfer pairing, R15 pull the bank book.
5. `["R1",…,"R15"].forEach(id=>{SCREENS[id]=async v=>{…};});` — creates fifteen screens in a loop. The inner function remembers `id`. `REXTRA[id]?REXTRA[id].h:""` adds the extras, and `if(REXTRA[id])REXTRA[id].on();` wires them after the page is drawn.
6. Lines 1358–1363 add specials: R9 Verify chain (recomputes hashes), R7 unknown-result resolver, and the metadata line.

**To change it safely:**
- A new report needs: a code in `MENU` and in this loop's array, a line in `RDESC`, and the Rust report builder.

### prototype/ui/index.html: theme, accent and density (lines 1365–1375)

**Purpose:** `// switch light or dark, the accent colour and the row density, and remember them`

**Flow:**
```
click Dark / accent dot / colour box / Compact ──► write localStorage (vfTheme, vfAccent, vfDens)
   ──► applyLook(): set <html data-theme / data-accent / data-density> or --accent ──► CSS variables do the rest
```

**Code (verbatim, lines 1455–1465 of ui/index.html):**
```javascript
const H=document.documentElement;
function contrast(hex){const c=hex.match(/\w\w/g).map(x=>parseInt(x,16)/255).map(v=>v<=.03928?v/12.92:Math.pow((v+.055)/1.055,2.4));const L=.2126*c[0]+.7152*c[1]+.0722*c[2];return 1.05/(L+.05);}
function applyLook(){const a=localStorage.vfAccent||"orange";if(a.startsWith("#")){H.style.setProperty("--accent",a);$("#custom").value=a;const k=contrast(a);$("#cwarn").textContent=k<3?`${k.toFixed(1)}:1, too light`:"";}else{H.style.removeProperty("--accent");H.dataset.accent=a;$("#cwarn").textContent="";}
  document.querySelectorAll("#sw button").forEach(b=>b.setAttribute("aria-pressed",b.dataset.a===a));
  H.dataset.theme=localStorage.vfTheme||"light";$("#theme").textContent=H.dataset.theme==="dark"?"Light":"Dark";H.dataset.density=localStorage.vfDens||"comfort";$("#dens").textContent=H.dataset.density==="compact"?"Comfortable":"Compact";}
document.querySelectorAll("#sw button").forEach(b=>b.onclick=()=>{localStorage.vfAccent=b.dataset.a;applyLook();});
$("#custom").oninput=e=>{localStorage.vfAccent=e.target.value;applyLook();};
$("#theme").onclick=()=>{localStorage.vfTheme=H.dataset.theme==="dark"?"light":"dark";applyLook();};
$("#dens").onclick=()=>{localStorage.vfDens=H.dataset.density==="compact"?"comfort":"compact";applyLook();};
$("#wsBtn").onclick=()=>go("C1");
$("#quit").onclick=async()=>{const ok=await dlg("Quit VoucherFlow","<p>Everything is already saved in the workspace file. Quit now?</p>",[["Cancel",null],["Quit","q",1]]);if(ok){await api("/api/quit",{}).catch(()=>0);document.body.innerHTML='<div class="empty" style="padding:80px"><h3>VoucherFlow has closed</h3>You can close this window.</div>';}};
```

**How it works, part by part:**
1. `const H=document.documentElement;` — the `<html>` element, where the three data attributes live.
2. `function contrast(hex)` — computes the contrast of a colour against white using the WCAG formula: `hex.match(/\w\w/g)` splits `#E95420` into three pairs, `parseInt(x,16)/255` converts each to 0–1, the `Math.pow` step linearises it, and `L` is the luminance. A result under 3 shows "too light" next to the custom colour box.
3. `applyLook()` — reads `localStorage.vfAccent||"orange"`. A value starting with `#` is a custom colour, set by `H.style.setProperty("--accent",a)`; otherwise a named accent is set with `H.dataset.accent=a` (this writes `data-accent`). It also sets the pressed state of the dots, the theme and the density, and the labels of the two buttons.
4. `$("#theme").onclick=()=>{localStorage.vfTheme=…;applyLook();};` — store the choice, then apply. Because the store is written first, the next start restores it.
5. `$("#quit").onclick=…` — confirms, calls `/api/quit`, then replaces the page with a closing message.

**To change it safely:**
- `localStorage` is per browser profile, so these settings are per window host, not per client.

### prototype/ui/index.html: palette, Ctrl+K and Ctrl+F (lines 1376–1393)

**Purpose:** `// one bar that jumps to a screen or finds data in the open client; Ctrl+F gives way to a filter that is in use`

**Flow:**
```
Ctrl+K ──► palette()  : screens whose code starts with the text or whose name contains it, then data hits
Ctrl+F ──► a screen filter has text? ──yes──► focus that filter box
                          │no
                          ▼
                    palette("find") : data only, 2+ characters ──► GET /api/search?q= (after 200 ms)
Enter / click on a data hit ──► CTX["q_"+screen] = the hit's text ──► go(screen)  (the screen's filter shows the row)
F1 ──► help for the current screen
```

**Code (verbatim, lines 1466–1483 of ui/index.html):**
```javascript
/* Dual-purpose bar (Ctrl+K, Ctrl+F): screens first, then the open client's data. Choosing a data hit opens
   its screen with the screen's filter set to the hit, so the row is in view. */
function palette(mode){
  const all=MENU.flatMap(m=>m[2]);const w=document.createElement("div");w.className="pal";w.innerHTML=`<input placeholder="${mode==="find"?"Find in this client: party, invoice no, narration, amount, ledger, rule…":"Go to a screen, or find data: P3, bank, Gokul, 4,20,000…"}" aria-label="Go to screen or find data"><div></div>`;document.body.appendChild(w);
  const inp=w.querySelector("input"),list=w.querySelector("div");let idx=0,hits=[],data=[],tm=0,seq=0;
  const draw=()=>{const t=inp.value.toLowerCase().trim();const scr=(mode==="find"&&t)?[]:all.filter(([r,n])=>!t||r.toLowerCase().startsWith(t)||n.toLowerCase().includes(t)).map(([r,n])=>({ref:r,label:n,kind:"Screen"}));
    hits=scr.concat(data);idx=Math.min(idx,Math.max(0,hits.length-1));
    list.innerHTML=hits.map((h,i)=>`<a data-i="${i}" class="${i===idx?"on":""}"><span>${h.kind==="Screen"?h.ref:esc(h.kind)}</span>${esc(h.label)}${h.detail?` <small style="opacity:.65">· ${esc(h.detail)}</small>`:""}</a>`).join("")||(t.length>1&&S.meta?'<a><span>…</span>No match in this client</a>':"");};
  const pick=h=>{close();if(h.kind!=="Screen"){CTX["q_"+h.ref]=h.q;if(h.account)CTX.acct=h.account;}go(h.ref);};
  const find=()=>{clearTimeout(tm);const t=inp.value.trim();if(t.length<2||!S.meta){data=[];draw();return;}const my=++seq;tm=setTimeout(async()=>{const r=await api(`/api/search?q=${encodeURIComponent(t)}`).catch(()=>[]);if(my===seq){data=r;draw();}},200);};
  const close=()=>w.remove();inp.oninput=()=>{idx=0;draw();find();};
  inp.onkeydown=e=>{if(e.key==="Escape")close();if(e.key==="ArrowDown"){e.preventDefault();idx=Math.min(hits.length-1,idx+1);draw();}if(e.key==="ArrowUp"){e.preventDefault();idx=Math.max(0,idx-1);draw();}if(e.key==="Enter"&&hits[idx])pick(hits[idx]);};
  list.onclick=e=>{const a=e.target.closest("a[data-i]");if(a)pick(hits[+a.dataset.i]);};inp.onblur=()=>setTimeout(close,150);draw();inp.focus();
}
$("#qk").onfocus=e=>{e.target.blur();palette();};
document.addEventListener("keydown",e=>{if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="k"){e.preventDefault();palette();}
  // Ctrl+F: when this screen's filter is in use, Ctrl+F goes to it; otherwise the global find bar opens
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="f"){e.preventDefault();const f=document.querySelector(".gfilt input");if(f&&f.value.trim()){f.focus();f.select();}else palette("find");}if(e.key==="F1"){e.preventDefault();CTX.help=helpFor(CUR);go("H1");}});
```

**How it works, part by part:**
1. `const all=MENU.flatMap(m=>m[2]);` — `flatMap` maps each group to its list of screens and joins the lists into one array of `[code,name]`.
2. `w.innerHTML=` — a box with one input and an empty list. The placeholder text depends on `mode`.
3. `let idx=0,hits=[],data=[],tm=0,seq=0;` — selected row, current results, data results, a timer and a request counter.
4. `draw()` — builds `scr` (screens) unless the mode is `find` with text, joins it with `data`, keeps `idx` in range with `Math.min(idx,Math.max(0,hits.length-1))`, and paints the list. Data hits show their kind and an optional detail.
5. `find()` — a debounce again, with a **sequence number**: `const my=++seq;` … `if(my===seq){data=r;draw();}` throws away an answer that arrives late for an older text.
6. `pick(h)` — closes the bar, and for a data hit stores the hit's text in `CTX["q_"+h.ref]` (and the bank account in `CTX.acct`), then calls `go(h.ref)`. The grid reads that key as its starting filter, so the row is in view.
7. Keys: Escape closes; arrow keys move `idx`; Enter picks; a click picks through `e.target.closest("a[data-i]")`; `inp.onblur=()=>setTimeout(close,150)` closes when focus leaves (the delay lets a click register first).
8. `$("#qk").onfocus=e=>{e.target.blur();palette();};` — clicking the read-only box in the top bar opens the palette.
9. The `keydown` listener (lines 1391–1393): `(e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="k"` covers Ctrl on Windows and Cmd on a Mac. For Ctrl+F: `const f=document.querySelector(".gfilt input");if(f&&f.value.trim()){f.focus();f.select();}else palette("find");` — when a grid filter is in use, Ctrl+F goes to it; otherwise the global find bar opens. `e.preventDefault()` stops the browser's own find.

**To change it safely:**
- `/api/search` returns items `{kind,ref,label,detail,q,account}`. Keep those keys.

### prototype/ui/index.html: start-up (lines 1395–1397)

**Purpose:** `// apply the saved look, check the session key, load state and open the first screen`

**Flow:**
```
applyLook() ──► no TOKEN? ──► "Start VoucherFlow from its program file"
            ──► refresh() fails? ──► "VoucherFlow is not running" + message
            ──► client open? ──► loadLedgers() ──► go P1      else go C1
```

**Code (verbatim, lines 1485–1487 of ui/index.html):**
```javascript
(async()=>{applyLook();if(!TOKEN){document.body.innerHTML='<div class="empty" style="padding:80px"><h3>Start VoucherFlow from its program file</h3>This page opens with a session key. Run VoucherFlow.exe again.</div>';return;}
  try{await refresh();}catch(e){document.body.innerHTML=`<div class="empty" style="padding:80px"><h3>VoucherFlow is not running</h3>${esc(e.message)}</div>`;return;}
  if(S.meta){await loadLedgers();go("P1");}else go("C1");})();
```

**How it works, part by part:**
1. `(async()=>{ … })();` — an async IIFE: defined and called at once, so `await` can be used at the top level of the script.
2. `if(!TOKEN){…return;}` — with no key the page cannot talk to the server, so it explains why and stops.
3. `try{await refresh();}catch(e){…}` — the first server call; a failure means the server is not running.
4. `if(S.meta){await loadLedgers();go("P1");}else go("C1");` — resume in Sales if a client was already open, else in Clients.

**To change it safely:**
- Keep `applyLook()` first, so the theme is right before anything else appears.

