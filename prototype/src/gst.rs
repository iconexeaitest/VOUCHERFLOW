//! GST working papers built from the workspace: GSTR-1 tables and upload JSON (R11), GSTR-3B credit
//! utilisation and the books / GSTR-1 / GSTR-3B tie (R12), ITC schedule, carry-forward and vendor letters (R13).
//! Every figure is derived from imported records; nothing here is filed. Review before use.

use crate::parse::Paise;
use crate::report::{Cell, Sheet};
use crate::{es, i, qj, s};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn sheet(name: &str, title: &str, h: &[(&str, f64)], rows: Vec<Vec<Cell>>, totals: Vec<usize>) -> Sheet {
    Sheet { name: name.into(), title: title.into(), headers: h.iter().map(|x| x.0.to_string()).collect(), widths: h.iter().map(|x| x.1).collect(), rows, totals, freeze_cols: 0 }
}
fn t(x: &str) -> Cell {
    Cell::T(x.to_string())
}

/// GST rates in use, including 40% from 22-09-2025.
const RATES: &[f64] = &[0.0, 0.1, 0.25, 1.0, 1.5, 3.0, 5.0, 6.0, 7.5, 12.0, 18.0, 28.0, 40.0];

pub fn eff_rate(taxable: Paise, tax: Paise) -> String {
    if taxable == 0 {
        return "0".into();
    }
    let r = tax as f64 * 100.0 / taxable as f64;
    let best = RATES.iter().copied().min_by(|a, b| (a - r).abs().partial_cmp(&(b - r).abs()).unwrap()).unwrap_or(0.0);
    fmt_rate(best)
}
fn fmt_rate(r: f64) -> String {
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// B2CL limit: invoice value above 1,00,000 from 01-08-2024 (Notification 12/2024-CT), 2,50,000 before.
pub fn b2cl_limit(date: &str) -> Paise {
    if date >= "2024-08-01" {
        10_000_000
    } else {
        25_000_000
    }
}

/// GSTR-1 section for a document from the books.
pub fn section(gstin: &str, pos: &str, doc_type: &str, total: Paise, date: &str, client_state: &str) -> &'static str {
    let note = doc_type != "INV";
    if !gstin.is_empty() {
        return if note { "cdnr" } else { "b2b" };
    }
    if pos == "96" {
        return if note { "cdnur" } else { "exp" };
    }
    let large = !pos.is_empty() && pos != client_state && total > b2cl_limit(date);
    match (note, large) {
        (false, true) => "b2cl",
        (true, true) => "cdnur",
        _ => "b2cs",
    }
}

/// One rate line of a document: (hsn, rate, taxable, igst, cgst, sgst, cess, qty, uqc)
/// HSN summary key: (part, HSN, UQC, rate) and sums: (taxable and four tax heads, quantity)
type HsnKey<P> = (P, String, String, String);
type HsnSum = ([i64; 5], f64);

pub type Line = (String, String, Paise, Paise, Paise, Paise, Paise, f64, String);

pub fn lines_of(d: &Value) -> Vec<Line> {
    let parsed: Vec<Value> = serde_json::from_str(&s(d, "lines")).unwrap_or_default();
    let mut out: Vec<Line> = parsed
        .iter()
        .filter_map(|l| {
            let a = l.as_array()?;
            let g = |k: usize| a.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
            let st = |k: usize| a.get(k).map(|x| x.as_str().map(|z| z.to_string()).unwrap_or_else(|| x.to_string())).unwrap_or_default();
            Some((st(0), st(1).trim_matches('"').to_string(), g(2), g(3), g(4), g(5), g(6), a.get(7).and_then(|x| x.as_f64()).unwrap_or(0.0), st(8)))
        })
        .collect();
    if out.is_empty() {
        out.push((s(d, "hsn"), String::new(), i(d, "taxable"), i(d, "igst"), i(d, "cgst"), i(d, "sgst"), i(d, "cess"), d.get("qty").and_then(|x| x.as_f64()).unwrap_or(0.0), s(d, "uqc")));
    }
    for l in out.iter_mut() {
        if l.1.is_empty() || l.1.contains('+') || l.1.parse::<f64>().is_err() {
            l.1 = eff_rate(l.2, l.3 + l.4 + l.5);
        }
        l.1 = fmt_rate(l.1.parse::<f64>().unwrap_or(0.0));
    }
    out
}

fn client_state(c: &Connection) -> String {
    crate::db::meta_get(c, "client_gstin").chars().take(2).collect()
}

/// Sales documents for the working papers: those from the sales register when any were imported,
/// otherwise those from a GSTR-1 file. Using both would count each invoice twice.
pub fn sales_where(c: &Connection) -> &'static str {
    let reg: i64 = c.query_row("SELECT COUNT(*) FROM doc WHERE kind='sales' AND batch_id IN (SELECT id FROM import_batch WHERE kind='sales')", [], |r| r.get(0)).unwrap_or(0);
    if reg > 0 {
        "kind='sales' AND batch_id IN (SELECT id FROM import_batch WHERE kind='sales')"
    } else {
        "kind='sales'"
    }
}

fn sales(c: &Connection, period: &str) -> Result<Vec<Value>, String> {
    let all = qj(c, &format!("SELECT * FROM doc WHERE {} ORDER BY doc_date, doc_no", sales_where(c)), &[])?;
    Ok(all.into_iter().filter(|d| period.is_empty() || mmyyyy(&s(d, "doc_date")) == period).collect())
}

pub fn mmyyyy(iso: &str) -> String {
    if iso.len() >= 7 {
        format!("{}{}", &iso[5..7], &iso[0..4])
    } else {
        String::new()
    }
}

fn sec_of(d: &Value, cs: &str) -> String {
    let st = s(d, "sec");
    if !st.is_empty() {
        return st;
    }
    section(&s(d, "gstin"), &s(d, "pos"), &s(d, "doc_type"), i(d, "total"), &s(d, "doc_date"), cs).into()
}

fn sign(d: &Value) -> i64 {
    if s(d, "doc_type") == "CRN" {
        -1
    } else {
        1
    }
}

/// Document series and number: "KSM/0412" -> ("KSM/", 412, width 4)
pub fn series(no: &str) -> (String, Option<u64>, usize) {
    let digits: String = no.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    if digits.is_empty() {
        return (no.to_string(), None, 0);
    }
    (no[..no.len() - digits.len()].to_string(), digits.parse().ok(), digits.len())
}

// ------------------------------------------------------------------ R11 GSTR-1 tables

pub fn r11(c: &Connection) -> Result<Vec<Sheet>, String> {
    let cs = client_state(c);
    let docs = sales(c, "")?;
    let m = |p: Paise| Cell::M(p);
    let mut secs: BTreeMap<String, [i64; 7]> = BTreeMap::new();
    let mut list = vec![];
    let mut b2cs: BTreeMap<(String, String, String), [i64; 5]> = BTreeMap::new();
    let mut hsn: BTreeMap<HsnKey<String>, HsnSum> = BTreeMap::new();
    for d in &docs {
        let sec = sec_of(d, &cs);
        let e = secs.entry(sec.clone()).or_default();
        e[0] += 1;
        for (k, f) in ["taxable", "igst", "cgst", "sgst", "cess", "total"].iter().enumerate() {
            e[k + 1] += if sec == "b2cs" { sign(d) } else { 1 } * i(d, f);
        }
        let mut flags = vec![];
        if s(d, "pos").is_empty() {
            flags.push("Place of supply blank");
        }
        if s(d, "hsn").is_empty() {
            flags.push("HSN blank");
        }
        if sec != "b2cs" {
            list.push(vec![t(&sec.to_uppercase()), t(&s(d, "gstin")), t(&s(d, "party")), t(&s(d, "doc_no")), t(&s(d, "doc_date")), t(&s(d, "doc_type")), t(&s(d, "pos")), m(i(d, "taxable")), m(i(d, "igst")), m(i(d, "cgst")), m(i(d, "sgst")), m(i(d, "cess")), m(i(d, "total")), t(&flags.join("; "))]);
        }
        let b2b = if s(d, "gstin").is_empty() { "B2C" } else { "B2B" };
        for l in lines_of(d) {
            let sg = sign(d);
            if sec == "b2cs" {
                let ty = if s(d, "pos").is_empty() || s(d, "pos") == cs { "INTRA" } else { "INTER" };
                let e = b2cs.entry((s(d, "pos"), ty.into(), l.1.clone())).or_default();
                for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                    e[k] += sg * v;
                }
            }
            let key = (b2b.to_string(), if l.0.is_empty() { "(blank)".into() } else { l.0.clone() }, if l.8.is_empty() { "NOS".into() } else { l.8.clone() }, l.1.clone());
            let e = hsn.entry(key).or_default();
            for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                e.0[k] += sg * v;
            }
            e.1 += sg as f64 * l.7;
        }
    }
    // Table 13: documents issued, by nature and series
    let mut series_map: BTreeMap<(String, String), Vec<(u64, usize)>> = BTreeMap::new();
    for d in &docs {
        let nat = match s(d, "doc_type").as_str() {
            "CRN" => "Credit note",
            "DBN" => "Debit note",
            _ => "Invoice for outward supply",
        };
        let (pre, n, w) = series(&s(d, "doc_no"));
        if let Some(n) = n {
            series_map.entry((nat.into(), pre)).or_default().push((n, w));
        }
    }
    let docrows: Vec<Vec<Cell>> = series_map
        .into_iter()
        .map(|((nat, pre), mut v)| {
            v.sort();
            v.dedup();
            let (lo, w) = v[0];
            let hi = v[v.len() - 1].0;
            let total = (hi - lo + 1) as i64;
            let gaps = total - v.len() as i64;
            vec![t(&nat), t(&format!("{pre}{lo:0w$}")), t(&format!("{pre}{hi:0w$}")), Cell::N(total), Cell::N(v.len() as i64), Cell::N(gaps), t(if gaps > 0 { "Numbers missing in the series: confirm they were cancelled, then report them as cancelled" } else { "" })]
        })
        .collect();
    let amend = qj(c, "SELECT sec, gstin, doc_no, orig, doc_date, taxable, igst+cgst+sgst+cess tax, total FROM doc WHERE kind='g1amend' ORDER BY sec, doc_date", &[])?;
    let hdr_money = [("Taxable", 15.0), ("IGST", 13.0), ("CGST", 13.0), ("SGST", 13.0), ("Cess", 11.0)];
    let with = |a: &[(&'static str, f64)]| -> Vec<(&'static str, f64)> { a.iter().copied().chain(hdr_money.iter().copied()).collect() };
    Ok(vec![
        sheet("Sections", "R11 GSTR-1 tables from the books: totals by section (B2CS net of credit notes)", &[("Section", 10.0), ("Docs", 8.0), ("Taxable", 16.0), ("IGST", 14.0), ("CGST", 14.0), ("SGST", 14.0), ("Cess", 12.0), ("Invoice value", 16.0)], secs.iter().map(|(k, v)| vec![t(&k.to_uppercase()), Cell::N(v[0]), m(v[1]), m(v[2]), m(v[3]), m(v[4]), m(v[5]), m(v[6])]).collect(), vec![2, 3, 4, 5, 6, 7]),
        sheet("Documents", "R11 B2B, B2CL, EXP, CDNR and CDNUR documents", &[("Section", 8.0), ("GSTIN", 18.0), ("Party", 26.0), ("Doc no", 14.0), ("Date", 11.0), ("Type", 6.0), ("POS", 5.0), ("Taxable", 15.0), ("IGST", 13.0), ("CGST", 13.0), ("SGST", 13.0), ("Cess", 11.0), ("Value", 15.0), ("Check", 30.0)], list, vec![7, 8, 9, 10, 11, 12]),
        sheet("B2CS", "R11 Table 7: B2C (small) by place of supply and rate", &with(&[("POS", 6.0), ("Supply", 8.0), ("Rate", 7.0)]), b2cs.into_iter().map(|((p, ty, r), v)| vec![t(&p), t(&ty), t(&r), m(v[0]), m(v[1]), m(v[2]), m(v[3]), m(v[4])]).collect(), vec![3, 4, 5, 6, 7]),
        sheet("HSN", "R11 Table 12: HSN summary, B2B and B2C apart", &with(&[("Part", 6.0), ("HSN/SAC", 12.0), ("UQC", 7.0), ("Rate", 7.0), ("Quantity", 11.0)]), hsn.into_iter().map(|((p, h, u, r), (v, q))| vec![t(&p), t(&h), t(&u), t(&r), t(&format!("{q:.2}")), m(v[0]), m(v[1]), m(v[2]), m(v[3]), m(v[4])]).collect(), vec![5, 6, 7, 8, 9]),
        sheet("Docs issued", "R11 Table 13: documents issued, by series", &[("Nature", 26.0), ("From", 14.0), ("To", 14.0), ("Total numbers", 10.0), ("In the books", 10.0), ("Missing", 9.0), ("Action", 60.0)], docrows, vec![]),
        sheet("Amendments", "R11 Amendments and GSTR-1A records imported (listed, not posted)", &[("Section", 10.0), ("GSTIN", 18.0), ("Doc no", 14.0), ("Original no", 14.0), ("Date", 11.0), ("Taxable", 15.0), ("Tax", 14.0), ("Value", 15.0)], amend.iter().map(|r| vec![t(&s(r, "sec")), t(&s(r, "gstin")), t(&s(r, "doc_no")), t(&s(r, "orig")), t(&s(r, "doc_date")), m(i(r, "taxable")), m(i(r, "tax")), m(i(r, "total"))]).collect(), vec![5, 6, 7]),
    ])
}

fn rupees(p: Paise) -> Value {
    json!((p as f64) / 100.0)
}
fn idt(iso: &str) -> String {
    crate::dmy(iso)
}

/// GSTR-1 JSON in the offline-tool layout for one return period (MMYYYY). Validate it in the
/// GST offline tool before upload: VoucherFlow checks the arithmetic, not the portal's schema version.
pub fn gstr1_json(c: &Connection, period: &str) -> Result<Value, String> {
    let cs = client_state(c);
    let docs = sales(c, period)?;
    if docs.is_empty() {
        return Err(format!("No sales documents dated in period {period}"));
    }
    let itm = |l: &Line, with_cs: bool| {
        let r: f64 = l.1.parse().unwrap_or(0.0);
        let mut det = json!({"txval": rupees(l.2), "rt": r, "csamt": rupees(l.6)});
        if l.3 != 0 || !with_cs {
            det["iamt"] = rupees(l.3);
        } else {
            det["camt"] = rupees(l.4);
            det["samt"] = rupees(l.5);
        }
        json!({"num": (r * 100.0) as i64 + 1, "itm_det": det})
    };
    let mut b2b: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut cdnr: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut b2cl: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut exp: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut cdnur = vec![];
    let mut b2cs: BTreeMap<(String, String, String), [i64; 5]> = BTreeMap::new();
    let mut hsn: BTreeMap<HsnKey<bool>, HsnSum> = BTreeMap::new();
    let mut doc_nos: BTreeMap<(i64, String), Vec<(u64, usize)>> = BTreeMap::new();
    for d in &docs {
        let sec = sec_of(d, &cs);
        let ls = lines_of(d);
        let intra = s(d, "pos") == cs;
        let base = json!({"val": rupees(i(d, "total")), "pos": s(d, "pos")});
        match sec.as_str() {
            "b2b" => {
                let mut x = base.clone();
                x["inum"] = json!(s(d, "doc_no"));
                x["idt"] = json!(idt(&s(d, "doc_date")));
                x["rchrg"] = json!(if i(d, "rcm") == 1 { "Y" } else { "N" });
                x["inv_typ"] = json!("R");
                x["itms"] = json!(ls.iter().map(|l| itm(l, intra)).collect::<Vec<_>>());
                b2b.entry(s(d, "gstin")).or_default().push(x);
            }
            "cdnr" => {
                let mut x = base.clone();
                x["ntty"] = json!(if s(d, "doc_type") == "DBN" { "D" } else { "C" });
                x["nt_num"] = json!(s(d, "doc_no"));
                x["nt_dt"] = json!(idt(&s(d, "doc_date")));
                x["rchrg"] = json!("N");
                x["inv_typ"] = json!("R");
                x["itms"] = json!(ls.iter().map(|l| itm(l, intra)).collect::<Vec<_>>());
                cdnr.entry(s(d, "gstin")).or_default().push(x);
            }
            "b2cl" => {
                b2cl.entry(s(d, "pos")).or_default().push(json!({"inum": s(d, "doc_no"), "idt": idt(&s(d, "doc_date")), "val": rupees(i(d, "total")), "itms": ls.iter().map(|l| itm(l, false)).collect::<Vec<_>>()}));
            }
            "exp" => {
                let ty = if i(d, "igst") > 0 { "WPAY" } else { "WOPAY" };
                exp.entry(ty.into()).or_default().push(json!({"inum": s(d, "doc_no"), "idt": idt(&s(d, "doc_date")), "val": rupees(i(d, "total")), "itms": ls.iter().map(|l| json!({"txval": rupees(l.2), "rt": l.1.parse::<f64>().unwrap_or(0.0), "iamt": rupees(l.3), "csamt": rupees(l.6)})).collect::<Vec<_>>()}));
            }
            "cdnur" => {
                let typ = if s(d, "pos") == "96" { if i(d, "igst") > 0 { "EXPWP" } else { "EXPWOP" } } else { "B2CL" };
                cdnur.push(json!({"typ": typ, "ntty": if s(d, "doc_type") == "DBN" { "D" } else { "C" }, "nt_num": s(d, "doc_no"), "nt_dt": idt(&s(d, "doc_date")), "val": rupees(i(d, "total")), "pos": s(d, "pos"), "itms": ls.iter().map(|l| itm(l, false)).collect::<Vec<_>>()}));
            }
            _ => {
                for l in &ls {
                    let ty = if s(d, "pos").is_empty() || intra { "INTRA" } else { "INTER" };
                    let e = b2cs.entry((s(d, "pos"), ty.into(), l.1.clone())).or_default();
                    for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                        e[k] += sign(d) * v;
                    }
                }
            }
        }
        for l in &ls {
            let e = hsn.entry((s(d, "gstin").is_empty(), l.0.clone(), if l.8.is_empty() { "NOS".into() } else { l.8.clone() }, l.1.clone())).or_default();
            for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                e.0[k] += sign(d) * v;
            }
            e.1 += sign(d) as f64 * l.7;
        }
        let nature = match s(d, "doc_type").as_str() {
            "CRN" => 5,
            "DBN" => 4,
            _ => 1,
        };
        let (pre, n, w) = series(&s(d, "doc_no"));
        if let Some(n) = n {
            doc_nos.entry((nature, pre)).or_default().push((n, w));
        }
    }
    let gstin = crate::db::meta_get(c, "client_gstin");
    let mut out = json!({"gstin": gstin, "fp": period, "version": "GST3.2.4", "hash": "hash"});
    if !b2b.is_empty() {
        out["b2b"] = json!(b2b.into_iter().map(|(k, v)| json!({"ctin": k, "inv": v})).collect::<Vec<_>>());
    }
    if !b2cl.is_empty() {
        out["b2cl"] = json!(b2cl.into_iter().map(|(k, v)| json!({"pos": k, "inv": v})).collect::<Vec<_>>());
    }
    if !exp.is_empty() {
        out["exp"] = json!(exp.into_iter().map(|(k, v)| json!({"exp_typ": k, "inv": v})).collect::<Vec<_>>());
    }
    if !cdnr.is_empty() {
        out["cdnr"] = json!(cdnr.into_iter().map(|(k, v)| json!({"ctin": k, "nt": v})).collect::<Vec<_>>());
    }
    if !cdnur.is_empty() {
        out["cdnur"] = json!(cdnur);
    }
    if !b2cs.is_empty() {
        out["b2cs"] = json!(b2cs
            .into_iter()
            .map(|((p, ty, r), v)| {
                let mut x = json!({"sply_ty": ty, "pos": p, "typ": "OE", "rt": r.parse::<f64>().unwrap_or(0.0), "txval": rupees(v[0]), "csamt": rupees(v[4])});
                if ty == "INTER" {
                    x["iamt"] = rupees(v[1]);
                } else {
                    x["camt"] = rupees(v[2]);
                    x["samt"] = rupees(v[3]);
                }
                x
            })
            .collect::<Vec<_>>());
    }
    let hrow = |(n, ((_, h, u, r), (v, q))): (usize, (HsnKey<bool>, HsnSum))| json!({"num": n + 1, "hsn_sc": h, "uqc": u, "qty": (q * 100.0).round() / 100.0, "rt": r.parse::<f64>().unwrap_or(0.0), "txval": rupees(v[0]), "iamt": rupees(v[1]), "camt": rupees(v[2]), "samt": rupees(v[3]), "csamt": rupees(v[4])});
    let (h_b2c, h_b2b): (Vec<_>, Vec<_>) = hsn.into_iter().partition(|((b2c, ..), _)| *b2c);
    out["hsn"] = json!({"hsn_b2b": h_b2b.into_iter().enumerate().map(hrow).collect::<Vec<_>>(), "hsn_b2c": h_b2c.into_iter().enumerate().map(hrow).collect::<Vec<_>>()});
    let mut det: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
    for ((nat, pre), mut v) in doc_nos {
        v.sort();
        v.dedup();
        let (lo, w) = v[0];
        let hi = v[v.len() - 1].0;
        let tot = hi - lo + 1;
        let list = det.entry(nat).or_default();
        let num = list.len() + 1;
        list.push(json!({"num": num, "from": format!("{pre}{lo:0w$}"), "to": format!("{pre}{hi:0w$}"), "totnum": tot, "cancel": tot - v.len() as u64, "net_issue": v.len()}));
    }
    out["doc_issue"] = json!({"doc_det": det.into_iter().map(|(k, v)| json!({"doc_num": k, "docs": v})).collect::<Vec<_>>()});
    Ok(out)
}

// ------------------------------------------------------------------ R12 GSTR-3B utilisation and the tie

pub const HEADS: [&str; 4] = ["IGST", "CGST", "SGST", "Cess"];

/// Set-off of output tax by ITC under s.49(5) CGST Act and Rule 88A:
/// IGST credit first against IGST, the rest against CGST and SGST (here, where own credit falls short first);
/// CGST and SGST credit only after IGST credit is used up, each against itself and then IGST;
/// CGST never against SGST or the reverse; cess only against cess. Returns (used[from][to], cash, credit left).
pub fn utilise(liab: [Paise; 4], credit: [Paise; 4]) -> ([[Paise; 4]; 4], [Paise; 4], [Paise; 4]) {
    let mut l = liab.map(|x| x.max(0));
    let mut cr = credit.map(|x| x.max(0));
    let mut used = [[0i64; 4]; 4];
    let mut take = |l: &mut [i64; 4], cr: &mut [i64; 4], from: usize, to: usize, cap: i64| {
        let a = cr[from].min(l[to]).min(cap);
        cr[from] -= a;
        l[to] -= a;
        used[from][to] += a;
    };
    take(&mut l, &mut cr, 0, 0, i64::MAX);
    let short_c = (l[1] - cr[1]).max(0);
    let short_s = (l[2] - cr[2]).max(0);
    let sum = short_c + short_s;
    if sum > 0 && cr[0] > 0 {
        let to_c = if cr[0] >= sum { short_c } else { ((cr[0] as i128 * short_c as i128) / sum as i128) as i64 };
        take(&mut l, &mut cr, 0, 1, to_c);
        let rest = short_s;
        take(&mut l, &mut cr, 0, 2, rest);
    }
    // Rule 88A: IGST credit must be used in full before CGST/SGST credit
    take(&mut l, &mut cr, 0, 1, i64::MAX);
    take(&mut l, &mut cr, 0, 2, i64::MAX);
    take(&mut l, &mut cr, 1, 1, i64::MAX);
    take(&mut l, &mut cr, 1, 0, i64::MAX);
    take(&mut l, &mut cr, 2, 2, i64::MAX);
    take(&mut l, &mut cr, 2, 0, i64::MAX);
    take(&mut l, &mut cr, 3, 3, i64::MAX);
    (used, l, cr)
}

fn heads(v: &Value) -> [Paise; 4] {
    [i(v, "igst"), i(v, "cgst"), i(v, "sgst"), i(v, "cess")]
}
fn one(c: &Connection, sql: &str) -> Result<Value, String> {
    Ok(qj(c, sql, &[])?.pop().unwrap_or(Value::Null))
}
const SG: &str = "CASE WHEN doc_type='CRN' THEN -1 ELSE 1 END";

/// Tax on purchases that a 17(5) keyword flags as possibly blocked.
fn blocked_tax(c: &Connection) -> Result<[Paise; 4], String> {
    let mut b = [0i64; 4];
    for d in qj(c, "SELECT * FROM doc WHERE kind='purchase' AND rcm=0", &[])? {
        if block_17_5(&format!("{} {} {}", s(&d, "party"), s(&d, "ledger"), s(&d, "note"))).is_some() {
            for (k, v) in heads(&d).iter().enumerate() {
                b[k] += sign(&d) * v;
            }
        }
    }
    Ok(b)
}

pub fn r12(c: &Connection) -> Result<Vec<Sheet>, String> {
    let q = |w: &str| one(c, &format!("SELECT COUNT(*) n, SUM({SG}*taxable) taxable, SUM({SG}*igst) igst, SUM({SG}*cgst) cgst, SUM({SG}*sgst) sgst, SUM({SG}*cess) cess FROM doc WHERE {w}"));
    let out = q(&format!("{} AND rcm=0", sales_where(c)))?;
    let rcm = q("kind IN ('gstr2b') AND rcm=1")?;
    let itc = q("kind='gstr2b' AND itc_avl=1 AND rcm=0")?;
    let blocked = blocked_tax(c)?;
    let liab = heads(&out);
    let rcm_h = heads(&rcm);
    let mut credit = heads(&itc);
    for k in 0..4 {
        credit[k] = (credit[k] + rcm_h[k] - blocked[k]).max(0);
    }
    let (used, cash, left) = utilise(liab, credit);
    let m = Cell::M;
    let hrow = |label: &str, v: [Paise; 4]| {
        let mut r = vec![t(label)];
        r.extend(v.iter().map(|x| m(*x)));
        r.push(m(v.iter().sum()));
        r
    };
    let inputs = vec![
        hrow("Output tax on outward supplies, 3.1(a) (sales net of credit notes)", liab),
        hrow("Reverse-charge tax, 3.1(d) (GSTR-2B): paid in cash, s.49(4)", rcm_h),
        hrow("ITC available, 4A(5) (GSTR-2B)", heads(&itc)),
        hrow("Add: ITC on reverse charge once paid, 4A(3)", rcm_h),
        hrow("Less: possibly blocked u/s 17(5) (keyword flags in R13)", blocked.map(|x| -x)),
        hrow("Net ITC used for set-off", credit),
    ];
    let mut util = vec![];
    for (k, h) in HEADS.iter().enumerate() {
        let mut r = vec![t(h), m(liab[k].max(0))];
        r.extend((0..4).map(|f| m(used[f][k])));
        r.push(m(cash[k]));
        r.push(m(cash[k] + rcm_h[k].max(0)));
        util.push(r);
    }
    let mut lr = vec![t("Credit carried forward"), Cell::E];
    lr.extend(left.iter().map(|x| m(*x)));
    lr.extend([Cell::E, Cell::E]);
    util.push(lr);
    // three-way tie
    let books = q("kind='sales' AND batch_id IN (SELECT id FROM import_batch WHERE kind='sales')")?;
    let g1 = one(c, "SELECT SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*taxable) taxable, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*igst) igst, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*cgst) cgst, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*sgst) sgst, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*cess) cess, COUNT(*) n FROM doc WHERE batch_id IN (SELECT id FROM import_batch WHERE kind='gstr1') AND kind IN ('sales','g1sum') AND COALESCE(sec,'') NOT IN ('hsn','docs')")?;
    let filed: Value = serde_json::from_str(&crate::db::meta_get(c, "g3b_filed")).unwrap_or(json!({}));
    let have_g1 = i(&g1, "n") > 0;
    let have_3b = filed.get("taxable").is_some();
    let mut tie = vec![];
    for (k, label) in ["taxable", "igst", "cgst", "sgst", "cess"].iter().enumerate() {
        let b = i(&books, label);
        let g = i(&g1, label);
        let f = i(&filed, label);
        let d1 = b - g;
        let d2 = g - f;
        let cell = |x: Paise, ok: bool| if !ok { Cell::E } else if x != 0 { Cell::MX(x) } else { Cell::M(0) };
        tie.push(vec![t(["Taxable value", "IGST", "CGST", "SGST", "Cess"][k]), m(b), if have_g1 { m(g) } else { Cell::E }, if have_3b { m(f) } else { Cell::E }, cell(d1, have_g1), cell(if have_g1 { d2 } else { b - f }, have_3b)]);
    }
    let note = format!(
        "{}{}",
        if have_g1 { "" } else { "No GSTR-1 file imported: import the filed GSTR-1 JSON in C2. " },
        if have_3b { format!("3B as filed entered by {} on {}.", s(&filed, "by"), s(&filed, "ts")) } else { "3B as filed not entered: use 'Enter filed 3B' on this report.".into() }
    );
    tie.push(vec![t(&note), Cell::E, Cell::E, Cell::E, Cell::E, Cell::E]);
    Ok(vec![
        sheet("Liability and ITC", "R12 GSTR-3B: liability and ITC used for set-off", &[("Line", 62.0), ("IGST", 14.0), ("CGST", 14.0), ("SGST", 14.0), ("Cess", 12.0), ("Total", 15.0)], inputs, vec![]),
        sheet("Utilisation", "R12 Set-off of ITC: s.49(5) and Rule 88A (IGST credit first; CGST and SGST never cross)", &[("Tax head", 14.0), ("Liability", 15.0), ("By IGST credit", 15.0), ("By CGST credit", 15.0), ("By SGST credit", 15.0), ("By cess credit", 14.0), ("Cash (forward charge)", 16.0), ("Cash incl. reverse charge", 18.0)], util, vec![]),
        sheet("Three-way tie", "R12 Tie of books, GSTR-1 as filed and GSTR-3B as filed", &[("Head", 26.0), ("Books (registers)", 17.0), ("GSTR-1 (imported)", 17.0), ("GSTR-3B (as filed)", 17.0), ("Books less GSTR-1", 17.0), ("GSTR-1 less 3B", 17.0)], tie, vec![]),
    ])
}

// ------------------------------------------------------------------ R13 ITC schedule, carry-forward, vendor letters

/// Keyword screen for s.17(5): returns the clause and keyword. A flag asks for a person's review; it does not decide.
pub fn block_17_5(text: &str) -> Option<String> {
    const K: &[(&str, &str)] = &[
        ("MOTOR CAR", "(a) motor vehicles"),
        ("CAR HIRE", "(a)/(b) motor vehicles"),
        ("VEHICLE", "(a) motor vehicles"),
        ("FOOD", "(b)(i) food and beverages"),
        ("CATERING", "(b)(i) outdoor catering"),
        ("RESTAURANT", "(b)(i) food and beverages"),
        ("BEAUTY", "(b)(i) beauty treatment"),
        ("HEALTH INSURANCE", "(b)(i) health services / insurance"),
        ("LIFE INSURANCE", "(b)(i) life insurance"),
        ("CLUB", "(b)(ii) club membership"),
        ("GYM", "(b)(ii) health and fitness centre"),
        ("HOLIDAY", "(b)(iii) travel benefits to employees"),
        ("LTC", "(b)(iii) leave travel"),
        ("WORKS CONTRACT", "(c) works contract for immovable property"),
        ("CONSTRUCTION", "(d) construction of immovable property"),
        ("CIVIL WORK", "(d) construction of immovable property"),
        ("GIFT", "(h) gifts and free samples"),
        ("PERSONAL", "(g) personal consumption"),
    ];
    let c = crate::classify::clean(text);
    K.iter().find(|(k, _)| c.contains(k)).map(|(k, cl)| format!("17(5){cl}: '{k}'"))
}

const GENERIC: &[&str] = &["TEXTILES", "TEXTILE", "MILLS", "TRADERS", "TRADING", "ENTERPRISES", "PRIVATE", "LIMITED", "COMPANY", "INDUSTRIES", "AGENCIES", "CORPORATION", "INDIA", "SONS", "EXPORTS", "SERVICES", "SOLUTIONS", "STORES"];

/// The most distinctive word of a party name, used to look for its payment in bank narrations.
pub fn party_token(party: &str) -> String {
    let c = crate::classify::clean(party);
    c.split(' ').filter(|w| w.len() >= 4 && !GENERIC.contains(w) && w.chars().all(|x| x.is_ascii_alphabetic())).max_by_key(|w| w.len()).unwrap_or("").to_string()
}

pub fn days_between(a: &str, b: &str) -> i64 {
    match (NaiveDate::parse_from_str(a, "%Y-%m-%d"), NaiveDate::parse_from_str(b, "%Y-%m-%d")) {
        (Ok(x), Ok(y)) => (y - x).num_days(),
        _ => 0,
    }
}

fn add_days(a: &str, n: i64) -> String {
    NaiveDate::parse_from_str(a, "%Y-%m-%d").map(|d| (d + chrono::Duration::days(n)).format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// Vendors whose invoices are in the books but missing from GSTR-2B, or there with other values.
pub fn letter_lines(c: &Connection) -> Result<Vec<Value>, String> {
    qj(c, "SELECT COALESCE(b.gstin, p.gstin) gstin, COALESCE(NULLIF(b.party,''), p.party) party, r.bucket, b.doc_no, b.doc_date, b.taxable, b.igst+b.cgst+b.sgst+b.cess btax, p.taxable ptaxable, p.igst+p.cgst+p.sgst+p.cess ptax
        FROM recon r JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id WHERE r.bucket IN ('ONLY_BOOKS','VALUE_DIFF') AND r.state<>'rejected' ORDER BY 1, b.doc_date", &[])
}

pub fn r13(c: &Connection) -> Result<Vec<Sheet>, String> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let pays = qj(c, "SELECT txn_date, narr, ledger, debit FROM bank WHERE debit>0", &[])?;
    let m = Cell::M;
    let mut rows = vec![];
    for d in qj(c, "SELECT * FROM doc WHERE kind='purchase' ORDER BY doc_date, doc_no", &[])? {
        let tax = i(&d, "igst") + i(&d, "cgst") + i(&d, "sgst") + i(&d, "cess");
        let blk = block_17_5(&format!("{} {} {}", s(&d, "party"), s(&d, "ledger"), s(&d, "note"))).unwrap_or_default();
        let dt = s(&d, "doc_date");
        let tok = party_token(&s(&d, "party"));
        let party_up = s(&d, "party").to_uppercase();
        let paid = pays.iter().find(|p| s(p, "txn_date") >= dt && (s(p, "ledger").to_uppercase() == party_up || (!tok.is_empty() && crate::classify::clean(&s(p, "narr")).contains(&tok))));
        let days = days_between(&dt, &today);
        let due = add_days(&dt, 180);
        let action = match (paid, days > 180) {
            (Some(_), _) => String::new(),
            (None, true) => "No payment found within 180 days: reverse the ITC with interest (s.16(2) second proviso) unless paid by other means".into(),
            (None, false) => format!("No payment found yet: pay by {} to keep the ITC", crate::dmy(&due)),
        };
        if s(&d, "doc_type") == "CRN" {
            continue;
        }
        rows.push(vec![t(&s(&d, "gstin")), t(&s(&d, "party")), t(&s(&d, "doc_no")), t(&dt), m(tax), t(&blk), Cell::N(days), t(&paid.map(|p| format!("{} {}", crate::dmy(&s(p, "txn_date")), crate::money(i(p, "debit")))).unwrap_or_else(|| "None found".into())), t(&action)]);
    }
    let cf = qj(c, "SELECT r.bucket, COALESCE(b.gstin,p.gstin) gstin, COALESCE(NULLIF(b.party,''),p.party) party, COALESCE(b.doc_no,p.doc_no) no, COALESCE(b.doc_date,p.doc_date) dt, COALESCE(p.period,'') period, COALESCE(b.igst+b.cgst+b.sgst+b.cess, p.igst+p.cgst+p.sgst+p.cess) tax
        FROM recon r LEFT JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id WHERE r.bucket IN ('ONLY_BOOKS','ONLY_2B','NOT_CAPTURED') OR (p.period<>'' AND b.doc_date<>'' AND p.period<>(substr(b.doc_date,6,2)||substr(b.doc_date,1,4)) AND r.bucket='MATCHED') ORDER BY 1, dt", &[])?;
    let cfrows = cf
        .iter()
        .map(|r| {
            let b = s(r, "bucket");
            let why = match b.as_str() {
                "ONLY_BOOKS" => "In the books, in no GSTR-2B imported: carry forward; claim in the period it appears in GSTR-2B (s.16(2)(aa)), within the s.16(4) time limit".to_string(),
                "MATCHED" => format!("Invoice of {} reflected in GSTR-2B of {}: claim in that period", crate::dmy(&s(r, "dt")), s(r, "period")),
                _ => "In GSTR-2B, not in the books: obtain the invoice, then add it in P3".into(),
            };
            vec![t(&b), t(&s(r, "gstin")), t(&s(r, "party")), t(&s(r, "no")), t(&s(r, "dt")), t(&s(r, "period")), m(i(r, "tax")), t(&why)]
        })
        .collect();
    let mut by: BTreeMap<(String, String), (i64, Paise)> = BTreeMap::new();
    for l in letter_lines(c)? {
        let e = by.entry((s(&l, "gstin"), s(&l, "party"))).or_default();
        e.0 += 1;
        e.1 += i(&l, "btax") - i(&l, "ptax");
    }
    let letters = by.into_iter().map(|((g, p), (n, x))| vec![t(&g), t(&p), Cell::N(n), m(x), t(&format!("letters\\{}.txt", crate::slug(&p)))]).collect();
    Ok(vec![
        sheet("ITC schedule", "R13 ITC schedule: 17(5) keyword flags and the 180-day payment test", &[("GSTIN", 18.0), ("Supplier", 26.0), ("Bill no", 14.0), ("Date", 11.0), ("ITC", 14.0), ("17(5) flag", 34.0), ("Days", 7.0), ("Payment found", 22.0), ("Action", 70.0)], rows, vec![4]),
        sheet("Carry-forward", "R13 ITC carry-forward and timing differences (from the P3 reconciliation)", &[("Bucket", 13.0), ("GSTIN", 18.0), ("Supplier", 26.0), ("Doc no", 14.0), ("Date", 11.0), ("2B period", 9.0), ("Tax", 14.0), ("Treatment", 80.0)], cfrows, vec![6]),
        sheet("Vendor letters", "R13 Vendor follow-up: invoices missing from GSTR-2B or with other values", &[("GSTIN", 18.0), ("Supplier", 30.0), ("Invoices", 9.0), ("Tax at stake", 15.0), ("Letter file", 40.0)], letters, vec![3]),
    ])
}

/// Writes one plain-text letter per vendor into the outbox. Returns (folder, files written).
pub fn write_letters(c: &Connection, outbox: &std::path::Path) -> Result<(String, usize), String> {
    let client = crate::db::meta_get(c, "client_name");
    let gstin = crate::db::meta_get(c, "client_gstin");
    let dir = outbox.join(format!("letters_{}", chrono::Local::now().format("%Y%m%d_%H%M")));
    std::fs::create_dir_all(&dir).map_err(es)?;
    let mut by: BTreeMap<(String, String), Vec<Value>> = BTreeMap::new();
    for l in letter_lines(c)? {
        by.entry((s(&l, "gstin"), s(&l, "party"))).or_default().push(l);
    }
    let n = by.len();
    for ((g, p), ls) in by {
        let mut body = format!(
            "To: {p}\r\nGSTIN: {g}\r\n\r\nSubject: Invoices not shown, or shown with other values, in our GSTR-2B\r\n\r\nDear Sir or Madam,\r\n\r\nWe recorded the invoices below in our books. They are not in our GSTR-2B, or they are there with values different from your invoice. Please check your GSTR-1 (or IFF). Upload or amend these invoices, so that we can take the input tax credit. If an invoice is not yours, please tell us.\r\n\r\n{:<18}{:<12}{:>16}{:>16}  {}\r\n",
            "Invoice no", "Date", "Taxable (Rs.)", "Tax (Rs.)", "In our GSTR-2B"
        );
        for l in &ls {
            let st = if s(l, "bucket") == "ONLY_BOOKS" { "Not shown".to_string() } else { format!("Shown with tax Rs. {}", crate::money(i(l, "ptax"))) };
            body += &format!("{:<18}{:<12}{:>16}{:>16}  {}\r\n", s(l, "doc_no"), crate::dmy(&s(l, "doc_date")), crate::money(i(l, "taxable")), crate::money(i(l, "btax")), st);
        }
        body += &format!("\r\nPlease reply by e-mail with the action taken.\r\n\r\nRegards,\r\n{client}\r\nGSTIN {gstin}\r\n");
        std::fs::write(dir.join(format!("{}.txt", crate::slug(&p))), body).map_err(es)?;
    }
    Ok((dir.to_string_lossy().to_string(), n))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rule_88a_igst_first_no_cgst_sgst_cross() {
        // liability IGST 100, CGST 300, SGST 300; credit IGST 400, CGST 50, SGST 500
        let (u, cash, left) = utilise([100, 300, 300, 0], [400, 50, 500, 0]);
        assert_eq!(u[0][0], 100);
        assert_eq!(u[0][1] + u[0][2], 300, "IGST credit used in full before CGST/SGST credit");
        assert_eq!(u[1][2], 0);
        assert_eq!(u[2][1], 0);
        assert_eq!(cash, [0, 0, 0, 0]);
        assert_eq!(left[0], 0);
        // every liability is paid by credit or cash
        for k in 0..4 {
            assert_eq!((0..4).map(|f| u[f][k]).sum::<i64>() + cash[k], [100, 300, 300, 0][k]);
        }
    }
    #[test]
    fn sections_follow_b2cl_limit() {
        assert_eq!(section("33AAAAA0000A1Z5", "33", "INV", 100, "2026-04-01", "33"), "b2b");
        assert_eq!(section("", "29", "INV", 10_000_001, "2026-04-01", "33"), "b2cl");
        assert_eq!(section("", "29", "INV", 10_000_000, "2026-04-01", "33"), "b2cs");
        assert_eq!(section("", "29", "INV", 20_000_000, "2024-07-01", "33"), "b2cs");
        assert_eq!(section("", "96", "INV", 5, "2026-04-01", "33"), "exp");
        assert_eq!(section("", "33", "CRN", 50_000_000, "2026-04-01", "33"), "b2cs");
    }
    #[test]
    fn series_and_rates() {
        assert_eq!(series("KSM/0412"), ("KSM/".to_string(), Some(412), 4));
        assert_eq!(eff_rate(10000, 1800), "18");
        assert_eq!(eff_rate(10000, 4000), "40");
        assert!(block_17_5("Sri Murugan Catering Services").is_some());
        assert!(block_17_5("Shree Lakshmi Cotton").is_none());
        assert_eq!(party_token("Shree Lakshmi Cotton Mills"), "LAKSHMI");
    }
}

#[cfg(test)]
mod props {
    use super::*;
    use proptest::prelude::*;
    proptest! {
        /// Every rupee of liability is paid once, by credit or cash; no credit is over-used; CGST and SGST never cross.
        #[test]
        fn utilisation_invariants(l in proptest::array::uniform4(0i64..10_000_000_000), cr in proptest::array::uniform4(0i64..10_000_000_000)) {
            let (u, cash, left) = utilise(l, cr);
            for k in 0..4 {
                prop_assert_eq!((0..4).map(|f| u[f][k]).sum::<i64>() + cash[k], l[k]);
                prop_assert_eq!((0..4).map(|t| u[k][t]).sum::<i64>() + left[k], cr[k]);
                prop_assert!(cash[k] >= 0 && left[k] >= 0);
            }
            prop_assert_eq!(u[1][2], 0);
            prop_assert_eq!(u[2][1], 0);
            prop_assert!(u[3][0] + u[3][1] + u[3][2] == 0 && u[0][3] + u[1][3] + u[2][3] == 0);
            // Rule 88A: CGST/SGST credit is touched only when no IGST credit is left
            if u[1].iter().sum::<i64>() + u[2].iter().sum::<i64>() > 0 { prop_assert_eq!(left[0], 0); }
        }
    }
}
