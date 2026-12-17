//! Bulk ledger mapping for sales and purchases, by GST rate and type of supply. One map line says, for one
//! kind (sales or purchase), one rate and one supply (Intra, Inter, Export), which sales or purchase ledger
//! takes the taxable value and, if wanted, which rate-wise tax ledgers take the tax (for example
//! Output CGST 9% and Output SGST 9% for 18% local sales). Blank tax ledgers fall back to the defaults in C3.
//! An invoice with several rates is posted with one line per rate. "Apply" writes the plan to each document
//! not yet posted (`doc.ledmap`); a ledger typed by hand or given in the register is kept unless overwrite is asked.

use crate::{db, es, i, qj, s, App};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct MapLine {
    pub rate: String,
    pub supply: String,
    pub ledger: String,
    #[serde(default)]
    pub led_igst: String,
    #[serde(default)]
    pub led_cgst: String,
    #[serde(default)]
    pub led_sgst: String,
    #[serde(default)]
    pub led_cess: String,
    pub taxable: i64,
    pub igst: i64,
    pub cgst: i64,
    pub sgst: i64,
    pub cess: i64,
}

const RATES: &[f64] = &[0.0, 0.1, 0.25, 1.0, 1.5, 3.0, 5.0, 6.0, 7.5, 12.0, 18.0, 28.0, 40.0];

/// "18", "18.00", "18%" -> "18"; "0.25" stays "0.25". Blank -> "".
pub fn rate_norm(r: &str) -> String {
    let t = r.trim().trim_end_matches('%').trim();
    match t.parse::<f64>() {
        Ok(f) => {
            let x = format!("{:.2}", f);
            x.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        Err(_) => String::new(),
    }
}

/// Rate from the tax when the register gives none: nearest GST rate within 0.5 points.
fn rate_from_tax(taxable: i64, tax: i64) -> String {
    if taxable == 0 {
        return "0".into();
    }
    let r = tax as f64 * 100.0 / taxable as f64;
    RATES.iter().map(|x| (x, (x - r).abs())).filter(|x| x.1 <= 0.5).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).map(|x| rate_norm(&x.0.to_string())).unwrap_or_else(|| rate_norm(&format!("{r:.2}")))
}

fn n(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}

/// Per-rate amounts of a document: from its `lines` JSON ([hsn, rate, taxable, igst, cgst, sgst, cess, ...]),
/// grouped by rate, else one line from the document totals. Lines that do not add up to the document fall back too.
pub fn rate_lines(doc: &Value) -> Vec<(String, i64, i64, i64, i64, i64)> {
    let mut by: BTreeMap<String, (i64, i64, i64, i64, i64)> = BTreeMap::new();
    if let Ok(arr) = serde_json::from_str::<Vec<Vec<Value>>>(&s(doc, "lines")) {
        for l in arr.iter().filter(|l| l.len() >= 7) {
            let (tx, ig, cg, sg, ce) = (n(&l[2]), n(&l[3]), n(&l[4]), n(&l[5]), n(&l[6]));
            let mut r = rate_norm(l[1].as_str().map(String::from).unwrap_or_else(|| l[1].to_string()).as_str());
            if r.is_empty() {
                r = rate_from_tax(tx, ig + cg + sg);
            }
            let e = by.entry(r).or_default();
            e.0 += tx;
            e.1 += ig;
            e.2 += cg;
            e.3 += sg;
            e.4 += ce;
        }
    }
    let sum = by.values().fold((0, 0, 0, 0, 0), |a, x| (a.0 + x.0, a.1 + x.1, a.2 + x.2, a.3 + x.3, a.4 + x.4));
    if by.is_empty() || sum != (i(doc, "taxable"), i(doc, "igst"), i(doc, "cgst"), i(doc, "sgst"), i(doc, "cess")) {
        let mut r = rate_norm(&s(doc, "rate"));
        if r.is_empty() || s(doc, "rate").contains('+') {
            r = rate_from_tax(i(doc, "taxable"), i(doc, "igst") + i(doc, "cgst") + i(doc, "sgst"));
        }
        return vec![(r, i(doc, "taxable"), i(doc, "igst"), i(doc, "cgst"), i(doc, "sgst"), i(doc, "cess"))];
    }
    by.into_iter().map(|(r, x)| (r, x.0, x.1, x.2, x.3, x.4)).collect()
}

/// Intra, Inter or Export for one document.
pub fn supply_of(doc: &Value, client_state: &str) -> &'static str {
    if s(doc, "sec").to_lowercase().starts_with("exp") {
        return "Export";
    }
    if i(doc, "igst") > 0 {
        return "Inter";
    }
    if i(doc, "cgst") > 0 || i(doc, "sgst") > 0 {
        return "Intra";
    }
    let other = if s(doc, "kind") == "purchase" { s(doc, "gstin").get(0..2).unwrap_or("").to_string() } else { s(doc, "pos") };
    if !other.is_empty() && !client_state.is_empty() && other != client_state {
        "Inter"
    } else {
        "Intra"
    }
}

/// Suggested names for one map line, in the chart library's spelling.
pub fn suggest_line(kind: &str, rate: &str, supply: &str) -> Value {
    let r: f64 = rate.parse().unwrap_or(0.0);
    let half = rate_norm(&format!("{}", r / 2.0));
    let (base, tax) = if kind == "sales" { ("Sales", "Output") } else { ("Purchase", "Input") };
    let ledger = match (supply, r > 0.0) {
        ("Export", true) if kind == "sales" => "Sales Export With Payment of IGST".to_string(),
        ("Export", false) if kind == "sales" => "Sales Export Without Payment of IGST".to_string(),
        ("Export", _) => format!("{base} Import {rate}%"),
        ("Inter", _) => format!("{base} Inter-State {rate}%"),
        _ => format!("{base} Local {rate}%"),
    };
    let (ig, cg, sg) = if r == 0.0 {
        (String::new(), String::new(), String::new())
    } else if supply == "Intra" {
        (String::new(), format!("{tax} CGST {half}%"), format!("{tax} SGST {half}%"))
    } else {
        (format!("{tax} IGST {rate}%"), String::new(), String::new())
    };
    json!({"kind": kind, "rate": rate, "supply": supply, "ledger": ledger, "led_igst": ig, "led_cgst": cg, "led_sgst": sg, "led_cess": ""})
}

fn client_state(c: &Connection) -> String {
    db::meta_get(c, "client_gstin").get(0..2).unwrap_or("").to_string()
}

const OPEN: &str = "status NOT IN ('posted','exported','confirmed_posted','paired','unknown')";

/// The rate and supply combinations found in documents not yet posted, with counts, values, the saved map
/// line and a suggestion for each.
pub fn overview(c: &Connection, kind: &str) -> Result<Value, String> {
    let st = client_state(c);
    let mut combos: BTreeMap<(String, String), (i64, i64, i64)> = BTreeMap::new();
    for d in qj(c, &format!("SELECT * FROM doc WHERE kind=?1 AND {OPEN}"), &[&kind])? {
        let sup = supply_of(&d, &st);
        for l in rate_lines(&d) {
            let e = combos.entry((l.0.clone(), sup.to_string())).or_default();
            e.0 += 1;
            e.1 += l.1;
            e.2 += l.2 + l.3 + l.4;
        }
    }
    let saved = qj(c, "SELECT * FROM ledger_map WHERE kind=?1", &[&kind])?;
    let mut keys: Vec<(String, String)> = combos.keys().cloned().collect();
    for m in &saved {
        let k = (s(m, "rate"), s(m, "supply"));
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys.sort_by(|a, b| a.0.parse::<f64>().unwrap_or(0.0).partial_cmp(&b.0.parse::<f64>().unwrap_or(0.0)).unwrap().then(a.1.cmp(&b.1)));
    let rows: Vec<Value> = keys
        .into_iter()
        .map(|(r, sup)| {
            let (docs, taxable, tax) = combos.get(&(r.clone(), sup.clone())).cloned().unwrap_or_default();
            let m = saved.iter().find(|m| s(m, "rate") == r && s(m, "supply") == sup).cloned();
            json!({"rate": r, "supply": sup, "docs": docs, "taxable": taxable, "tax": tax, "map": m, "suggest": suggest_line(kind, &r, &sup)})
        })
        .collect();
    let mapped: i64 = c.query_row(&format!("SELECT COUNT(*) FROM doc WHERE kind=?1 AND {OPEN} AND COALESCE(ledmap,'')<>''"), [kind], |x| x.get(0)).map_err(es)?;
    let open: i64 = c.query_row(&format!("SELECT COUNT(*) FROM doc WHERE kind=?1 AND {OPEN}"), [kind], |x| x.get(0)).map_err(es)?;
    Ok(json!({"kind": kind, "rows": rows, "open_docs": open, "mapped_docs": mapped}))
}

pub fn save(app: &App, kind: &str, rows: &[Value]) -> Result<usize, String> {
    if kind != "sales" && kind != "purchase" {
        return Err("kind must be sales or purchase".into());
    }
    let c = app.c()?;
    let mut n = 0;
    for r in rows {
        let (rate, sup, led) = (rate_norm(&s(r, "rate")), s(r, "supply"), s(r, "ledger").trim().to_string());
        if !["Intra", "Inter", "Export"].contains(&sup.as_str()) {
            return Err(format!("Supply must be Intra, Inter or Export (got '{sup}')"));
        }
        if led.is_empty() {
            c.execute("DELETE FROM ledger_map WHERE kind=?1 AND rate=?2 AND supply=?3", params![kind, rate, sup]).map_err(es)?;
            continue;
        }
        c.execute(
            "INSERT INTO ledger_map(kind,rate,supply,ledger,led_igst,led_cgst,led_sgst,led_cess,updated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(kind,rate,supply) DO UPDATE SET ledger=excluded.ledger,led_igst=excluded.led_igst,led_cgst=excluded.led_cgst,led_sgst=excluded.led_sgst,led_cess=excluded.led_cess,updated=excluded.updated",
            params![kind, rate, sup, led, s(r, "led_igst").trim(), s(r, "led_cgst").trim(), s(r, "led_sgst").trim(), s(r, "led_cess").trim(), db::now()],
        )
        .map_err(es)?;
        n += 1;
    }
    app.audit("map.save", &format!("{n} {kind} map line(s) saved"))?;
    Ok(n)
}

/// Writes the map to every open document of the kind. Returns (mapped, kept, unmapped).
pub fn apply(app: &App, kind: &str, overwrite: bool) -> Result<Value, String> {
    let c = app.c()?;
    let st = client_state(c);
    let maps = qj(c, "SELECT * FROM ledger_map WHERE kind=?1", &[&kind])?;
    let default = db::meta_get(c, if kind == "sales" { "led_sales" } else { "led_purchase" });
    let (mut mapped, mut kept, mut unmapped) = (0, 0, 0);
    let mut missing: BTreeMap<String, i64> = BTreeMap::new();
    for d in qj(c, &format!("SELECT * FROM doc WHERE kind=?1 AND {OPEN}"), &[&kind])? {
        let led = s(&d, "ledger");
        let had_map = !s(&d, "ledmap").is_empty();
        if !overwrite && !had_map && !led.is_empty() && !led.eq_ignore_ascii_case(&default) {
            kept += 1;
            continue;
        }
        let sup = supply_of(&d, &st);
        let mut lines = vec![];
        let mut ok = true;
        for (r, tx, ig, cg, sg, ce) in rate_lines(&d) {
            match maps.iter().find(|m| s(m, "rate") == r && s(m, "supply") == sup) {
                Some(m) => lines.push(MapLine { rate: r, supply: sup.into(), ledger: s(m, "ledger"), led_igst: s(m, "led_igst"), led_cgst: s(m, "led_cgst"), led_sgst: s(m, "led_sgst"), led_cess: s(m, "led_cess"), taxable: tx, igst: ig, cgst: cg, sgst: sg, cess: ce }),
                None => {
                    ok = false;
                    *missing.entry(format!("{r}% {sup}")).or_default() += 1;
                }
            }
        }
        if !ok {
            unmapped += 1;
            continue;
        }
        let mut names: Vec<String> = vec![];
        for l in &lines {
            if !names.contains(&l.ledger) {
                names.push(l.ledger.clone());
            }
        }
        c.execute("UPDATE doc SET ledger=?1, ledmap=?2 WHERE id=?3", params![names.join(" + "), serde_json::to_string(&lines).map_err(es)?, i(&d, "id")]).map_err(es)?;
        mapped += 1;
    }
    app.audit("map.apply", &format!("{kind}: {mapped} mapped, {kept} kept (ledger set by hand or register), {unmapped} without a map line{}", if overwrite { ", overwrite" } else { "" }))?;
    Ok(json!({"mapped": mapped, "kept": kept, "unmapped": unmapped, "missing": missing}))
}

/// The plan stored on a document, if any.
pub fn plan_of(doc: &Value) -> Vec<MapLine> {
    serde_json::from_str(&s(doc, "ledmap")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates() {
        assert_eq!(rate_norm("18.00"), "18");
        assert_eq!(rate_norm("0.25%"), "0.25");
        assert_eq!(rate_norm("abc"), "");
        assert_eq!(rate_from_tax(10000, 1800), "18");
        assert_eq!(rate_from_tax(10000, 0), "0");
    }
    #[test]
    fn multi_rate_lines_and_suggestions() {
        let d = json!({"taxable": 30000, "igst": 0, "cgst": 2050, "sgst": 2050, "cess": 0, "rate": "5+18",
            "lines": "[[\"\",\"5\",10000,0,250,250,0,0,\"\"],[\"\",\"18\",20000,0,1800,1800,0,0,\"\"]]"});
        let l = rate_lines(&d);
        assert_eq!(l.len(), 2);
        assert_eq!(l[1], ("5".to_string(), 10000, 0, 250, 250, 0));
        let sg = suggest_line("sales", "18", "Intra");
        assert_eq!(s(&sg, "ledger"), "Sales Local 18%");
        assert_eq!(s(&sg, "led_cgst"), "Output CGST 9%");
        assert_eq!(s(&suggest_line("purchase", "12", "Inter"), "led_igst"), "Input IGST 12%");
        // lines that do not add up fall back to one line from the totals
        let bad = json!({"taxable": 100, "igst": 18, "cgst": 0, "sgst": 0, "cess": 0, "rate": "", "lines": "[[\"\",\"5\",50,0,0,0,0,0,\"\"]]"});
        assert_eq!(rate_lines(&bad), vec![("18".to_string(), 100, 18, 0, 0, 0)]);
    }
}
