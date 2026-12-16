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
