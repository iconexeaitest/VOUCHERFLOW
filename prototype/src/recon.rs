//! GSTR-2B vs purchase register. Deterministic passes, strongest key first.
//! A key with more than one candidate on either side is AMBIGUOUS and is never guessed.
//! P5 (similar number within value tolerance) is a proposal only: the user accepts or rejects it.

use crate::parse::Paise;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct R {
    pub id: i64,
    pub gstin: String,
    pub pan: String,
    pub doc_type: String,
    pub no: String,
    pub norm: String,
    pub date: String,
    pub taxable: Paise,
    pub tax: Paise,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Line {
    pub books: Option<i64>,
    pub portal: Option<i64>,
    pub pass: String,
    pub bucket: String, // MATCHED, VALUE_DIFF, PROPOSED, AMBIGUOUS, ONLY_BOOKS, ONLY_2B, NOT_CAPTURED
    pub flags: Vec<String>,
    pub d_taxable: Paise,
    pub d_tax: Paise,
}

fn days(a: &str, b: &str) -> i64 {
    let p = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    match (p(a), p(b)) {
        (Some(x), Some(y)) => (x - y).num_days().abs(),
        _ => i64::MAX,
    }
}

/// Edit distance with adjacent swaps (optimal string alignment). No fuzzy match under 5 characters.
fn similar(a: &str, b: &str) -> bool {
    if a.len() < 5 || b.len() < 5 {
        return false;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut prev2: Vec<usize> = prev.clone();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + if a[i - 1] == b[j - 1] { 0 } else { 1 });
            // two neighbouring characters swapped counts as one slip
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cur[j] = cur[j].min(prev2[j - 2] + 1);
            }
        }
        prev2 = prev;
        prev = cur;
    }
    prev[b.len()] <= 1
}

pub fn run(books: &[R], portal: &[R], tol: Paise, win_days: i64) -> Vec<Line> {
    let mut out = vec![];
    let mut used_b: HashSet<i64> = HashSet::new();
    let mut used_p: HashSet<i64> = HashSet::new();
    let mut ambiguous_b: HashSet<i64> = HashSet::new();
    let mut ambiguous_p: HashSet<i64> = HashSet::new();

    // books rows with no invoice number cannot be keyed
    for b in books.iter().filter(|b| b.norm.is_empty()) {
        used_b.insert(b.id);
        out.push(Line { books: Some(b.id), portal: None, pass: "-".into(), bucket: "NOT_CAPTURED".into(), flags: vec!["No invoice number in books".into()], d_taxable: 0, d_tax: 0 });
    }

    type KeyFn = fn(&R) -> String;
    let passes: [(&str, KeyFn, bool); 4] = [
        ("P1 GSTIN+No+Date", |r| format!("{}|{}|{}|{}", r.gstin, r.doc_type, r.norm, r.date), false),
        ("P2 PAN+No+Date", |r| format!("{}|{}|{}|{}", r.pan, r.doc_type, r.norm, r.date), false),
        ("P3 GSTIN+No, date window", |r| format!("{}|{}|{}", r.gstin, r.doc_type, r.norm), true),
        ("P4 PAN+No, date window", |r| format!("{}|{}|{}", r.pan, r.doc_type, r.norm), true),
    ];
    for (name, key, windowed) in passes {
        let mut bi: HashMap<String, Vec<&R>> = HashMap::new();
        let mut pi: HashMap<String, Vec<&R>> = HashMap::new();
        for b in books.iter().filter(|b| !used_b.contains(&b.id) && !ambiguous_b.contains(&b.id)) {
            bi.entry(key(b)).or_default().push(b);
        }
        for p in portal.iter().filter(|p| !used_p.contains(&p.id) && !ambiguous_p.contains(&p.id)) {
            pi.entry(key(p)).or_default().push(p);
        }
        let mut keys: Vec<&String> = bi.keys().collect();
        keys.sort();
        for k in keys {
            let bs = &bi[k];
            let Some(ps) = pi.get(k) else { continue };
            let ps: Vec<&&R> = if windowed { ps.iter().filter(|p| bs.iter().any(|b| days(&b.date, &p.date) <= win_days)).collect() } else { ps.iter().collect() };
            if ps.is_empty() {
                continue;
            }
            if bs.len() > 1 || ps.len() > 1 {
                for b in bs {
                    ambiguous_b.insert(b.id);
                }
                for p in &ps {
                    ambiguous_p.insert(p.id);
                }
                out.push(Line {
                    books: Some(bs[0].id),
                    portal: Some(ps[0].id),
                    pass: name.into(),
                    bucket: "AMBIGUOUS".into(),
                    flags: vec![format!("{} books row(s) and {} 2B row(s) share this key", bs.len(), ps.len())],
                    d_taxable: 0,
                    d_tax: 0,
                });
                continue;
            }
            let (b, p) = (bs[0], ps[0]);
            used_b.insert(b.id);
            used_p.insert(p.id);
            let dt = b.taxable - p.taxable;
            let dx = b.tax - p.tax;
            let mut flags = vec![];
            if b.date != p.date {
                flags.push(format!("Date differs by {} day(s)", days(&b.date, &p.date)));
            }
            if b.gstin != p.gstin {
                flags.push(format!("GSTIN differs: books {} / 2B {}", if b.gstin.is_empty() { "-" } else { &b.gstin }, p.gstin));
            }
            if b.no.trim() != p.no.trim() {
                flags.push(format!("Number written differently: {} / {}", b.no, p.no));
            }
            let bucket = if dt.abs() <= tol && dx.abs() <= tol { "MATCHED" } else { "VALUE_DIFF" };
            out.push(Line { books: Some(b.id), portal: Some(p.id), pass: name.into(), bucket: bucket.into(), flags, d_taxable: dt, d_tax: dx });
        }
    }

    // P5: same GSTIN, similar number, value within tolerance -> proposal only, unique both ways
    let rest_b: Vec<&R> = books.iter().filter(|b| !used_b.contains(&b.id) && !ambiguous_b.contains(&b.id)).collect();
    let rest_p: Vec<&R> = portal.iter().filter(|p| !used_p.contains(&p.id) && !ambiguous_p.contains(&p.id)).collect();
    let mut cand: Vec<(i64, i64)> = vec![];
    for b in &rest_b {
        for p in &rest_p {
            if b.gstin == p.gstin && b.doc_type == p.doc_type && similar(&b.norm, &p.norm) && (b.taxable - p.taxable).abs() <= tol && (b.tax - p.tax).abs() <= tol {
                cand.push((b.id, p.id));
            }
        }
    }
    for (bid, pid) in &cand {
        let nb = cand.iter().filter(|c| c.0 == *bid).count();
        let np = cand.iter().filter(|c| c.1 == *pid).count();
        if nb == 1 && np == 1 {
            let b = rest_b.iter().find(|x| x.id == *bid).unwrap();
            let p = rest_p.iter().find(|x| x.id == *pid).unwrap();
            used_b.insert(*bid);
            used_p.insert(*pid);
            out.push(Line {
                books: Some(*bid),
                portal: Some(*pid),
                pass: "P5 similar number".into(),
                bucket: "PROPOSED".into(),
                flags: vec![format!("Books {} looks like 2B {}: accept or reject", b.no, p.no)],
                d_taxable: b.taxable - p.taxable,
                d_tax: b.tax - p.tax,
            });
        }
    }

    for b in books.iter().filter(|b| !used_b.contains(&b.id) && !ambiguous_b.contains(&b.id)) {
        out.push(Line { books: Some(b.id), portal: None, pass: "-".into(), bucket: "ONLY_BOOKS".into(), flags: vec!["Not in 2B: ask supplier to file / check period".into()], d_taxable: b.taxable, d_tax: b.tax });
    }
    for p in portal.iter().filter(|p| !used_p.contains(&p.id) && !ambiguous_p.contains(&p.id)) {
        out.push(Line { books: None, portal: Some(p.id), pass: "-".into(), bucket: "ONLY_2B".into(), flags: vec!["Not in books: record or confirm not ours".into()], d_taxable: -p.taxable, d_tax: -p.tax });
    }
    // ambiguous rows that were not already reported as the head of an ambiguous line
    let heads_b: HashSet<i64> = out.iter().filter(|l| l.bucket == "AMBIGUOUS").filter_map(|l| l.books).collect();
    let heads_p: HashSet<i64> = out.iter().filter(|l| l.bucket == "AMBIGUOUS").filter_map(|l| l.portal).collect();
    for id in ambiguous_b.iter().filter(|i| !heads_b.contains(i)) {
        out.push(Line { books: Some(*id), portal: None, pass: "-".into(), bucket: "AMBIGUOUS".into(), flags: vec!["Shares a key with another row".into()], d_taxable: 0, d_tax: 0 });
    }
    for id in ambiguous_p.iter().filter(|i| !heads_p.contains(i)) {
        out.push(Line { books: None, portal: Some(*id), pass: "-".into(), bucket: "AMBIGUOUS".into(), flags: vec!["Shares a key with another row".into()], d_taxable: 0, d_tax: 0 });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(id: i64, g: &str, no: &str, d: &str, t: Paise) -> R {
        R { id, gstin: g.into(), pan: crate::parse::pan_of(g), doc_type: "INV".into(), no: no.into(), norm: crate::parse::inv_norm(no), date: d.into(), taxable: t, tax: t * 18 / 100 }
    }
    #[test]
    fn passes() {
        let g = "33AABCS1429B1ZB";
        let g2 = "29AABCS1429B1ZC"; // same PAN, other state
        let books = vec![
            r(1, g, "SLC/101", "2026-04-10", 100000),
            r(2, g, "SLC-0102", "2026-04-11", 50000),
            r(3, g2, "B/77", "2026-04-12", 70000),
            r(4, g, "SLC/104", "2026-04-02", 30000),
            r(5, g, "X/1", "2026-04-15", 10000),
            r(6, g, "", "2026-04-15", 10000),
            r(7, g, "ABC12345", "2026-04-20", 90000),
        ];
        let portal = vec![
            r(11, g, "SLC/101", "2026-04-10", 100000),
            r(12, g, "SLC/102", "2026-04-11", 50500),
            r(13, "33AABCS1429B1ZB", "B/77", "2026-04-12", 70000),
            r(14, g, "SLC/104", "2026-04-20", 30000),
            r(15, g, "Y/9", "2026-04-15", 20000),
            r(17, g, "ABC12346", "2026-04-20", 90000),
        ];
        let out = run(&books, &portal, 100, 30);
        let find = |b: i64| out.iter().find(|l| l.books == Some(b)).unwrap();
        assert_eq!(find(1).bucket, "MATCHED");
        assert!(find(1).pass.starts_with("P1"));
        assert_eq!(find(2).bucket, "VALUE_DIFF");
        assert!(find(3).pass.starts_with("P2"));
        assert!(find(4).pass.starts_with("P3"));
        assert_eq!(find(5).bucket, "ONLY_BOOKS");
        assert_eq!(find(6).bucket, "NOT_CAPTURED");
        assert_eq!(find(7).bucket, "PROPOSED");
        assert!(out.iter().any(|l| l.portal == Some(15) && l.bucket == "ONLY_2B"));
    }
    #[test]
    fn ambiguous_not_guessed() {
        let g = "33AABCS1429B1ZB";
        let books = vec![r(1, g, "7", "2026-04-10", 100), r(2, g, "007", "2026-04-10", 100)];
        let portal = vec![r(11, g, "7", "2026-04-10", 100)];
        let out = run(&books, &portal, 100, 30);
        assert!(out.iter().all(|l| l.bucket == "AMBIGUOUS"));
        assert!(!out.iter().any(|l| l.bucket == "MATCHED"));
    }
    #[test]
    fn no_fuzzy_on_short() {
        assert!(!similar("A12", "A13"));
        assert!(similar("ABC12345", "ABC12346"));
        assert!(similar("TP2026001234", "TP2026001243"), "a swap of two digits is one slip");
        assert!(!similar("TP2026001234", "TP2026004321"));
    }
}
