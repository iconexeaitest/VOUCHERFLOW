//! Bank statements in PDF with a text layer (including password-protected ones). The running balance
//! decides whether each amount is a withdrawal or a deposit, so column order in the PDF does not matter.
//! Scanned (image-only) PDFs have no text layer: they need OCR, which this build does not include.

use crate::parse::{self, BankRead, BankRow, Paise};
use regex::Regex;

/// Text of every page, one string per page.
/// Page text, and whether it came from OCR (scanned pages).
pub fn text(bytes: &[u8], password: &str) -> Result<(Vec<String>, bool), String> {
    let doc = if password.is_empty() { lopdf::Document::load_mem(bytes) } else { lopdf::Document::load_mem_with_options(bytes, lopdf::LoadOptions::with_password(password)) };
    let doc = doc.map_err(|e| {
        let m = e.to_string();
        if m.to_lowercase().contains("password") || m.to_lowercase().contains("decrypt") || m.to_lowercase().contains("encrypt") {
            if password.is_empty() {
                "This PDF is protected by a password. Enter the password in C2 and import again.".to_string()
            } else {
                "The PDF password is not correct".to_string()
            }
        } else {
            format!("The PDF could not be read: {m}")
        }
    })?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let mut out = vec![];
    for p in pages {
        out.push(doc.extract_text(&[p]).unwrap_or_default());
    }
    if out.iter().all(|t| t.trim().is_empty()) {
        let pages = crate::ocr::pdf_images(&doc)?;
        if pages.iter().all(|p| p.is_empty()) {
            return Err("The PDF has no text layer and no page images that VoucherFlow can read.".into());
        }
        let mut txt = vec![];
        for imgs in pages {
            let mut t = String::new();
            for img in imgs {
                t += &crate::ocr::image_text(&img)?;
                t.push('\n');
            }
            txt.push(t);
        }
        return Ok((txt, true));
    }
    Ok((out, false))
}

fn money_re() -> Regex {
    Regex::new(r"(?i)(?:^|\s)(-?(?:\d{1,3}(?:,\d{2,3})+|\d+)\.\d{2})(\s*(?:CR|DR)\b)?").unwrap()
}

/// Reads statement rows from page text. A row starts with a date; its last amount is the balance and the
/// one before it the transaction amount.
pub fn read(pages: &[String]) -> Result<BankRead, String> {
    let date_re = Regex::new(r"^\s*(\d{1,2}[-/.](?:\d{1,2}|[A-Za-z]{3})[-/.]\d{2,4})\b").unwrap();
    let mre = money_re();
    let mut recs: Vec<(String, String)> = vec![];
    let mut opening: Option<Paise> = None;
    for line in pages.iter().flat_map(|p| p.lines()) {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let up = l.to_uppercase();
        if opening.is_none() && recs.is_empty() && (up.contains("OPENING BALANCE") || up.contains("BALANCE B/F") || up.contains("BROUGHT FORWARD")) {
            opening = mre.captures_iter(l).last().and_then(|c| signed(&c));
            if !date_re.is_match(l) {
                continue;
            }
        }
        if let Some(c) = date_re.captures(l) {
            if let Some(d) = parse::date(&c[1]) {
                recs.push((d, l[c.get(0).unwrap().end()..].to_string()));
                continue;
            }
        }
        if let Some(r) = recs.last_mut() {
            if !(up.contains("PAGE ") || up.starts_with("STATEMENT") || up.contains("CLOSING BALANCE")) {
                r.1.push(' ');
                r.1.push_str(l);
            }
        }
    }
    let mut rows = vec![];
    let mut skipped = vec![];
    let mut breaks = vec![];
    let mut prev = opening;
    for (k, (d, body)) in recs.iter().enumerate() {
        let caps: Vec<_> = mre.captures_iter(body).collect();
        if caps.len() < 2 {
            skipped.push(format!("row {}: fewer than two amounts ({})", k + 1, body.chars().take(60).collect::<String>()));
            continue;
        }
        let bal = signed(&caps[caps.len() - 1]).unwrap_or(0);
        let amts: Vec<Paise> = caps[..caps.len() - 1].iter().filter_map(|c| parse::amt(&c[1])).map(|a| a.abs()).filter(|a| *a > 0).collect();
        let amt = amts.last().copied().unwrap_or(0);
        let narr_end = caps[0].get(0).unwrap().start();
        let narr = body[..narr_end].split_whitespace().collect::<Vec<_>>().join(" ");
        let (debit, credit) = match prev {
            Some(p) if p - amt == bal => (amt, 0),
            Some(p) if p + amt == bal => (0, amt),
            Some(_) => {
                breaks.push(rows.len() + 1);
                guess(&narr, amt)
            }
            None => guess(&narr, amt),
        };
        prev = Some(bal);
        rows.push(BankRow { src_row: rows.len() + 1, date: d.clone(), narr, reference: String::new(), debit, credit, balance: Some(bal) });
    }
    if rows.is_empty() {
        return Err("No statement rows found in the PDF text (no lines starting with a date and ending in amounts)".into());
    }
    if opening.is_none() {
        skipped.push("No opening balance line: the first row's direction was read from its narration; check it".into());
    }
    Ok(BankRead { rows, skipped, balance_breaks: breaks, has_balance: true, looks_swapped: false })
}

fn signed(c: &regex::Captures) -> Option<Paise> {
    let v = parse::amt(&c[1])?;
    let dr = c.get(2).map(|m| m.as_str().trim().eq_ignore_ascii_case("DR")).unwrap_or(false);
    Some(if dr { -v.abs() } else { v })
}

fn guess(narr: &str, amt: Paise) -> (Paise, Paise) {
    let c = crate::classify::clean(narr);
    if c.contains("BY ") || c.starts_with("BY") || c.contains(" CR ") || c.contains("DEPOSIT") || c.contains("CREDIT") || c.contains("INT CR") {
        (0, amt)
    } else {
        (amt, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Document, Object, Stream};
    pub fn make_pdf(lines: &[&str]) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"});
        let mut ops = String::from("BT /F1 9 Tf 40 800 Td 12 TL\n");
        for l in lines {
            ops += &format!("({}) Tj T*\n", l.replace('(', "\\(").replace(')', "\\)"));
        }
        ops += "ET";
        let content = doc.add_object(Stream::new(dictionary! {}, ops.into_bytes()));
        let page = doc.add_object(dictionary! {"Type" => "Page", "Parent" => pages_id, "Contents" => content, "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}}, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()]});
        doc.objects.insert(pages_id, Object::Dictionary(dictionary! {"Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1}));
        let cat = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages_id});
        doc.trailer.set("Root", cat);
        let id = Object::String(b"vf-test-file-id0".to_vec(), lopdf::StringFormat::Hexadecimal);
        doc.trailer.set("ID", Object::Array(vec![id.clone(), id]));
        let mut b = vec![];
        doc.save_to(&mut b).unwrap();
        b
    }
    #[test]
    fn reads_text_pdf_by_balance() {
        let b = make_pdf(&["HDFC BANK Statement of account", "Opening Balance 1,00,000.00", "01/04/2026 NEFT CR-TIRUPUR GARMENTS 50,000.00 1,50,000.00", "02/04/2026 UPI/RENT/KUMAR 20,000.00 1,30,000.00", "03/04/2026 ATM WDL 5,000.00 1,25,000.00"]);
        let t = text(&b, "").unwrap().0;
        let r = read(&t).unwrap();
        assert_eq!(r.rows.len(), 3, "{t:?}");
        assert_eq!((r.rows[0].credit, r.rows[1].debit, r.rows[2].debit), (5_000_000, 2_000_000, 500_000));
        assert!(r.balance_breaks.is_empty());
    }
    #[test]
    fn password_pdf() {
        use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
        use lopdf::{EncryptionState, EncryptionVersion, Permissions};
        use std::collections::BTreeMap;
        use std::sync::Arc;
        let plain = make_pdf(&["Opening Balance 1,000.00", "01/04/2026 BY CASH 500.00 1,500.00", "02/04/2026 CHQ 12 200.00 1,300.00"]);
        let mut doc = Document::load_mem(&plain).unwrap();
        let cf: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
        let mut filters = BTreeMap::new();
        filters.insert(b"StdCF".to_vec(), cf);
        let v = EncryptionVersion::V4 { document: &doc, encrypt_metadata: true, crypt_filters: filters, stream_filter: b"StdCF".to_vec(), string_filter: b"StdCF".to_vec(), owner_password: "owner", user_password: "1234", permissions: Permissions::all() };
        let st = EncryptionState::try_from(v).unwrap();
        doc.encrypt(&st).unwrap();
        let mut b = vec![];
        doc.save_to(&mut b).unwrap();
        assert!(text(&b, "").is_err());
        let r = read(&text(&b, "1234").unwrap().0).unwrap();
        assert_eq!((r.rows[0].credit, r.rows[1].debit), (50_000, 20_000));
    }
}
