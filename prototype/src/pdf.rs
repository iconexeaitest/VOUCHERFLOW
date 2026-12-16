//! A small PDF writer for report summaries: A4 landscape, Helvetica (metric twin of Arial, built into every
//! PDF reader, so no font is embedded), 14 pt headings, tables at a size that fits the page width.
//! Text is WinAnsi; the rupee sign is written as "Rs.".

use crate::report::{Cell, Sheet};

const W: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn ascii(s: &str) -> String {
    s.replace('\u{20b9}', "Rs.").replace(['\u{2013}', '\u{2014}', '\u{2212}'], "-").replace(['\u{2018}', '\u{2019}'], "'").replace(['\u{201c}', '\u{201d}'], "\"").replace('\u{00d7}', "x").chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).collect()
}

pub fn width(s: &str, size: f64, bold: bool) -> f64 {
    let w: u32 = s.chars().map(|c| W.get((c as usize).wrapping_sub(32)).copied().unwrap_or(556) as u32).sum();
    w as f64 * size / 1000.0 * if bold { 1.06 } else { 1.0 }
}

fn fit(s: &str, size: f64, max: f64, bold: bool) -> String {
    let s = ascii(s);
    if width(&s, size, bold) <= max {
        return s;
    }
    let mut out = String::new();
    for ch in s.chars() {
        if width(&format!("{out}{ch}..."), size, bold) > max {
            break;
        }
        out.push(ch);
    }
    out + "..."
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")
}

struct Page {
    ops: String,
}

impl Page {
    fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, s: &str) {
        self.ops += &format!("BT /{} {size:.1} Tf {x:.1} {y:.1} Td ({}) Tj ET\n", if bold { "F2" } else { "F1" }, esc(&ascii(s)));
    }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64) {
        self.ops += &format!("{w:.2} w {x1:.1} {y1:.1} m {x2:.1} {y2:.1} l S\n");
    }
}

fn cell_text(c: &Cell) -> (String, bool, bool) {
    match c {
        Cell::T(t) => (if t.len() == 10 && t.as_bytes().get(4) == Some(&b'-') { crate::dmy(t) } else { t.clone() }, false, false),
        Cell::M(p) => (crate::money(*p), true, false),
        Cell::N(n) => (n.to_string(), true, false),
        Cell::B(t) => (t.clone(), false, true),
        Cell::MB(p) | Cell::MX(p) => (crate::money(*p), true, true),
        Cell::E => (String::new(), false, false),
    }
}

/// Renders the report sheets. `meta` lines go under the title of every sheet's first page.
pub fn render(report_title: &str, meta: &[(&str, String)], sheets: &[Sheet]) -> Vec<u8> {
    let (pw, ph, mx) = (842.0, 595.0, 36.0);
    let usable = pw - 2.0 * mx;
    let mut pages: Vec<Page> = vec![];
    let foot = meta.iter().find(|m| m.0 == "Client").map(|m| m.1.clone()).unwrap_or_default();
    for sh in sheets {
        let total_w: f64 = sh.widths.iter().sum::<f64>().max(1.0);
        let scale = usable / total_w;
        let cols: Vec<f64> = sh.widths.iter().map(|w| w * scale).collect();
        let size = (7.0 * (scale / 5.0)).clamp(6.0, 9.0);
        let row_h = size + 4.0;
        let mut sums = vec![0i64; sh.headers.len()];
        for r in &sh.rows {
            for (k, c) in r.iter().enumerate() {
                if let Cell::M(p) = c {
                    sums[k] += p;
                }
            }
        }
        let mut i = 0usize;
        let mut first = true;
        loop {
            let mut p = Page { ops: "0 0 0 RG 0 0 0 rg\n".into() };
            let mut y = ph - mx - 14.0;
            if first {
                p.text(mx, y, 14.0, true, &format!("{report_title}: {}", sh.title));
                p.ops += "0.72 0.53 0.04 RG\n";
                p.line(mx, y - 5.0, mx + usable, y - 5.0, 1.6);
                p.ops += "0 0 0 RG\n";
                y -= 20.0;
                for chunk in meta.chunks(4) {
                    p.text(mx, y, 8.0, false, &chunk.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("    "));
                    y -= 11.0;
                }
                y -= 6.0;
            } else {
                p.text(mx, y, 10.0, true, &format!("{} (continued)", sh.title));
                y -= 18.0;
            }
            // header
            let mut x = mx;
            for (k, h) in sh.headers.iter().enumerate() {
                p.text(x + 2.0, y, size, true, &fit(h, size, cols[k] - 4.0, true));
                x += cols[k];
            }
            p.line(mx, y - 3.0, mx + usable, y - 3.0, 0.6);
            y -= row_h;
            while i < sh.rows.len() && y > mx + 24.0 {
                let mut x = mx;
                for (k, c) in sh.rows[i].iter().enumerate() {
                    let (t, right, bold) = cell_text(c);
                    let t = fit(&t, size, cols[k] - 4.0, bold);
                    let tx = if right { x + cols[k] - 2.0 - width(&t, size, bold) } else { x + 2.0 };
                    p.text(tx, y, size, bold, &t);
                    x += cols[k];
                }
                y -= row_h;
                i += 1;
            }
            let done = i >= sh.rows.len();
            if done && !sh.totals.is_empty() && !sh.rows.is_empty() {
                p.line(mx, y + row_h - 3.0, mx + usable, y + row_h - 3.0, 0.4);
                let mut x = mx;
                for (k, w) in cols.iter().enumerate() {
                    if k == 0 {
                        p.text(x + 2.0, y, size, true, "Total");
                    } else if sh.totals.contains(&k) {
                        let t = crate::money(sums[k]);
                        p.text(x + w - 2.0 - width(&t, size, true), y, size, true, &t);
                    }
                    x += w;
                }
            }
            if sh.rows.is_empty() {
                p.text(mx, y, size + 1.0, false, "No records.");
            }
            pages.push(p);
            first = false;
            if done {
                break;
            }
        }
    }
    let n = pages.len();
    for (k, p) in pages.iter_mut().enumerate() {
        p.text(mx, 20.0, 7.0, false, &format!("{foot}  |  VoucherFlow {}  |  page {} of {n}", crate::VERSION, k + 1));
    }
    // objects: 1 catalog, 2 pages, 3 F1, 4 F2, then (page, content) pairs
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Count {n} /Kids [{}] >>", (0..n).map(|k| format!("{} 0 R", 5 + 2 * k)).collect::<Vec<_>>().join(" ")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into(),
    ];
    for (k, p) in pages.iter().enumerate() {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", 6 + 2 * k));
        objs.push(format!("<< /Length {} >>\nstream\n{}endstream", p.ops.len(), p.ops));
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offs = vec![];
    for (k, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", k + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_is_well_formed_and_readable() {
        let sh = Sheet { name: "S".into(), title: "Test (one)".into(), headers: vec!["Party".into(), "Amount".into()], widths: vec![30.0, 15.0], rows: (0..120).map(|k| vec![Cell::T(format!("Party {k} \u{20b9}")), Cell::M(k * 100)]).collect(), totals: vec![1], freeze_cols: 0 };
        let b = render("R0", &[("Client", "Demo".into())], &[sh]);
        assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
        let doc = lopdf::Document::load_mem(&b).expect("lopdf reads it");
        assert!(doc.get_pages().len() >= 2);
        let txt = doc.extract_text(&[1]).unwrap();
        assert!(txt.contains("Party 0 Rs."), "{txt}");
    }
}
