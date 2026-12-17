"""Checks the study material against the code: every block headed
'**Code (verbatim, lines A–B of <file>):**' must equal those lines of that file.
Run from the repository root:  python3 docs/study/verify_study.py
Exit code 0 when every block matches. Run it after changing code that a study part quotes."""
import pathlib, re, sys
root = pathlib.Path(__file__).resolve().parents[2]
head = re.compile(r"\*\*Code \(verbatim, lines (\d+)\s*[–-]\s*(\d+) of `?([^`):]+?)`?\):\*\*")
bad = total = 0
for doc in sorted((root / "docs" / "study").glob("[0-9]*.md")):
    lines = doc.read_text(encoding="utf-8").split("\n")
    k = 0
    while k < len(lines):
        m = head.search(lines[k])
        if not m:
            k += 1
            continue
        a, b, rel = int(m[1]), int(m[2]), m[3].strip()
        j = k + 1
        while j < len(lines) and not re.match(r"^(```|~~~~)", lines[j]):
            j += 1
        fence = lines[j][:4] if lines[j].startswith("~~~~") else "```"
        e = j + 1
        while e < len(lines) and not lines[e].startswith(fence):
            e += 1
        block = lines[j + 1:e]
        cands = [root / rel, root / "prototype" / rel] + [root / d / rel for d in ("prototype/src", "prototype/tests", "prototype/tools", "prototype/ui", "docs/guide_src")]
        src = next((c for c in cands if c.is_file()), None)
        total += 1
        if src is None:
            bad += 1; print(f"{doc.name}:{k+1}: file not found: {rel}")
        else:
            want = src.read_text(encoding="utf-8").split("\n")[a - 1:b]
            if [x.rstrip() for x in block] != [x.rstrip() for x in want]:
                bad += 1; print(f"{doc.name}:{k+1}: block differs from {rel} lines {a}-{b}")
        k = e + 1
print(f"{total - bad} of {total} verbatim blocks match the code")
sys.exit(1 if bad else 0)
