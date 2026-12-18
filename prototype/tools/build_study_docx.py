"""Builds the codebase study library as one Word file: docs/study/VoucherFlow_Codebase_Library.docx.
Source: docs/study/00_*.md to 08_*.md (the verbatim code boxes are checked by docs/study/verify_study.py first).
Format rule of the firm: Arial, headings 14 pt, body 12 pt; code in Consolas 9.5 pt so long lines fit the page.
Usage, from the repository root:  python3 prototype/tools/build_study_docx.py
Needs pandoc and python-docx."""
import glob, os, re, subprocess, sys, tempfile
from docx import Document
from docx.enum.section import WD_ORIENT
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from docx.shared import Cm, Pt, RGBColor

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
STUDY = os.path.join(ROOT, "docs", "study")
OUT = os.path.join(STUDY, "VoucherFlow_Codebase_Library.docx")
FONT, CODE = "Arial", "Consolas"
ACCENT = RGBColor(0xB0, 0x7D, 0x00)  # dark yellow, used for heading rules


def set_font(style, name, size, bold=None, color=None):
    style.font.name = name
    style.font.size = Pt(size)
    rpr = style.element.get_or_add_rPr()
    fonts = rpr.find(qn("w:rFonts"))
    if fonts is None:
        fonts = OxmlElement("w:rFonts")
        rpr.append(fonts)
    for k in ("w:asciiTheme", "w:hAnsiTheme", "w:eastAsiaTheme", "w:cstheme"):
        fonts.attrib.pop(qn(k), None)  # a theme font would override the named font
    for k in ("w:ascii", "w:hAnsi", "w:cs", "w:eastAsia"):
        fonts.set(qn(k), name)
    if bold is not None:
        style.font.bold = bold
    if color is not None:
        style.font.color.rgb = color


def bottom_rule(style):
    ppr = style.element.get_or_add_pPr()
    bdr = OxmlElement("w:pBdr")
    b = OxmlElement("w:bottom")
    for k, v in (("w:val", "single"), ("w:sz", "8"), ("w:space", "2"), ("w:color", "B07D00")):
        b.set(qn(k), v)
    bdr.append(b)
    ppr.append(bdr)


def sty(d, name):
    """A style by name, ignoring case (pandoc's reference file names its built-in styles in lower case)."""
    return next((s for s in d.styles if (s.name or "").lower() == name.lower()), None)


def reference_docx(path):
    with open(path, "wb") as f:
        f.write(subprocess.run(["pandoc", "--print-default-data-file", "reference.docx"], capture_output=True, check=True).stdout)
    d = Document(path)
    for name in ("Normal", "Body Text", "First Paragraph", "Compact", "Block Text"):
        if sty(d, name):
            set_font(sty(d, name), FONT, 12)
    for name in ("Title", "Subtitle", "Heading 1", "Heading 2", "Heading 3", "Heading 4", "TOC Heading"):
        if sty(d, name):
            set_font(sty(d, name), FONT, 14, bold=True, color=RGBColor(0x1F, 0x1F, 0x1F))
    for name in ("Heading 1", "Heading 2", "Title"):
        if sty(d, name):
            bottom_rule(sty(d, name))
    for name in ("Source Code", "Verbatim Char"):
        if sty(d, name):
            set_font(sty(d, name), CODE, 9.5)
    for s in d.sections:
        s.page_height, s.page_width = Cm(29.7), Cm(21.0)
        s.orientation = WD_ORIENT.PORTRAIT
        s.left_margin = s.right_margin = Cm(1.8)
        s.top_margin = s.bottom_margin = Cm(1.8)
    d.save(path)


def merged_markdown():
    parts = sorted(p for p in glob.glob(os.path.join(STUDY, "[0-9][0-9]_*.md")))
    out = []
    for p in parts:
        t = open(p, encoding="utf-8").read()
        # Links between study files do not work inside one Word file: keep the text, drop the target.
        t = re.sub(r"\[([^\]]+)\]\((?!https?://)[^)]+\)", r"\1", t)
        out.append(t.strip() + "\n\n")
    return parts, "\n".join(out)


def finish(path):
    d = Document(path)
    for t in d.tables:
        for row in t.rows:
            for cell in row.cells:
                for p in cell.paragraphs:
                    for r in p.runs:
                        r.font.size = Pt(10) if r.font.name != CODE else Pt(9)
    # code blocks: a light grey band so they read as code
    for p in d.paragraphs:
        if (p.style.name or "").lower() == "source code":
            ppr = p._p.get_or_add_pPr()
            shd = OxmlElement("w:shd")
            shd.set(qn("w:val"), "clear")
            shd.set(qn("w:fill"), "F4F4F4")
            ppr.append(shd)
    for s in d.sections:
        fp = s.footer.paragraphs[0] if s.footer.paragraphs else s.footer.add_paragraph()
        fp.text = "VoucherFlow codebase library · fictional demo data only · MIT licence"
        fp.alignment = WD_ALIGN_PARAGRAPH.CENTER
        for r in fp.runs:
            r.font.size = Pt(9)
            r.font.name = FONT
    # Word fills the table of contents when the file opens.
    upd = OxmlElement("w:updateFields")
    upd.set(qn("w:val"), "true")
    d.settings.element.append(upd)
    # Document defaults: Arial 12 pt for any text without a style of its own.
    rpr = d.styles.element.find(qn("w:docDefaults")).find(qn("w:rPrDefault")).find(qn("w:rPr"))
    f = rpr.find(qn("w:rFonts"))
    if f is not None:
        for k in list(f.attrib):
            del f.attrib[k]
        for k in ("w:ascii", "w:hAnsi", "w:cs", "w:eastAsia"):
            f.set(qn(k), FONT)
    d.core_properties.title = "VoucherFlow codebase library"
    d.core_properties.author = "VoucherFlow"
    d.save(path)


def main():
    check = subprocess.run([sys.executable, os.path.join(STUDY, "verify_study.py")], capture_output=True, text=True, cwd=ROOT)
    last = (check.stdout.strip().splitlines() or ["?"])[-1]
    print("verify_study:", last)
    m = re.search(r"(\d+) of (\d+)", last)
    if not m or m.group(1) != m.group(2):
        sys.exit("Study code boxes do not all match the code; fix them before building the Word file.")
    tmp = tempfile.mkdtemp(prefix="vf_docx_")
    ref = os.path.join(tmp, "reference.docx")
    reference_docx(ref)
    parts, md = merged_markdown()
    src = os.path.join(tmp, "library.md")
    version = re.search(r'^version = "([^"]+)"', open(os.path.join(ROOT, "prototype", "Cargo.toml")).read(), re.M).group(1)
    head = f"---\ntitle: VoucherFlow codebase library\nsubtitle: Version {version} · what each part of the code does, its syntax, and why\n---\n\n"
    open(src, "w", encoding="utf-8").write(head + md)
    subprocess.run(["pandoc", src, "-f", "gfm-tex_math_dollars+yaml_metadata_block", "-o", OUT, "--reference-doc", ref, "--toc", "--toc-depth=2", "--no-highlight"], check=True)
    finish(OUT)
    print(f"wrote {os.path.relpath(OUT, ROOT)} from {len(parts)} part(s), {os.path.getsize(OUT) // 1024} KB")


if __name__ == "__main__":
    main()
