"""Make a scanned-looking bank statement (PNG and a JPEG-in-PDF) for the OCR test. Fictional data."""
import sys, os
from PIL import Image, ImageDraw, ImageFont, ImageFilter
out = sys.argv[1] if len(sys.argv) > 1 else "tests/data"
font = next((f for f in ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"] if os.path.exists(f)), None)
F = ImageFont.truetype(font, 26) if font else ImageFont.load_default()
rows = [("Statement of account  Kaveri Spinning Mills (demo)", None),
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
