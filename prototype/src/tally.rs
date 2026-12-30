//! TallyPrime XML over HTTP. Builders are deterministic and checked before anything is sent:
//! Dr = Cr in paise, GST heads consistent, date inside the FY, ledgers named.
//! One voucher per request, so every record gets its own Tally answer in the posting register.

use crate::parse::Paise;
use regex::Regex;
use std::collections::HashMap;
use std::time::Duration;

pub fn xe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}
pub fn unxe(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Paise -> "1234.50" (Tally amount, sign applied by the caller).
pub fn money(p: Paise) -> String {
    let neg = p < 0;
    let a = p.abs();
    format!("{}{}.{:02}", if neg { "-" } else { "" }, a / 100, a % 100)
}

#[derive(Clone, Debug)]
pub struct Leg {
    pub ledger: String,
    /// positive = debit, negative = credit (paise)
    pub dr: Paise,
    pub bill: Option<String>,
    /// cost centre (division) under the Primary Cost Category
    pub cc: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Voucher {
    pub vtype: String,
    pub date: String, // ISO
    pub number: String,
    pub reference: String,
    pub party: String,
    pub narration: String,
    pub legs: Vec<Leg>,
}

impl Voucher {
    pub fn balance(&self) -> Paise {
        self.legs.iter().map(|l| l.dr).sum()
    }
    pub fn amount(&self) -> Paise {
        self.legs.iter().filter(|l| l.dr > 0).map(|l| l.dr).sum()
    }
    pub fn to_xml(&self) -> String {
        let mut s = format!(
            "<VOUCHER VCHTYPE=\"{vt}\" ACTION=\"Create\" OBJVIEW=\"Accounting Voucher View\"><DATE>{d}</DATE><VOUCHERTYPENAME>{vt}</VOUCHERTYPENAME>",
            vt = xe(&self.vtype),
            d = crate::parse::tally_date(&self.date)
        );
        if !self.number.is_empty() {
            s += &format!("<VOUCHERNUMBER>{}</VOUCHERNUMBER>", xe(&self.number));
        }
        if !self.reference.is_empty() {
            s += &format!("<REFERENCE>{}</REFERENCE><REFERENCEDATE>{}</REFERENCEDATE>", xe(&self.reference), crate::parse::tally_date(&self.date));
        }
        if !self.party.is_empty() {
            s += &format!("<PARTYLEDGERNAME>{}</PARTYLEDGERNAME>", xe(&self.party));
        }
        s += &format!("<PERSISTEDVIEW>Accounting Voucher View</PERSISTEDVIEW><NARRATION>{}</NARRATION>", xe(&self.narration));
        for l in &self.legs {
            // Tally: debit = ISDEEMEDPOSITIVE Yes with a negative amount; credit = No with a positive amount
            let deemed = if l.dr > 0 { "Yes" } else { "No" };
            let amount = money(-l.dr);
            s += &format!("<ALLLEDGERENTRIES.LIST><LEDGERNAME>{}</LEDGERNAME><ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT>", xe(&l.ledger));
            if let Some(b) = &l.bill {
                s += &format!("<BILLALLOCATIONS.LIST><NAME>{}</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>{amount}</AMOUNT></BILLALLOCATIONS.LIST>", xe(b));
            }
            if let Some(cc) = l.cc.as_ref().filter(|x| !x.is_empty()) {
                s += &format!("<CATEGORYALLOCATIONS.LIST><CATEGORY>Primary Cost Category</CATEGORY><ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><COSTCENTREALLOCATIONS.LIST><NAME>{}</NAME><AMOUNT>{amount}</AMOUNT></COSTCENTREALLOCATIONS.LIST></CATEGORYALLOCATIONS.LIST>", xe(cc));
            }
            s += "</ALLLEDGERENTRIES.LIST>";
        }
        s += "</VOUCHER>";
        s
    }
}

pub fn envelope_vouchers(company: &str, inner: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters</REPORTNAME><STATICVARIABLES><SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY></STATICVARIABLES></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{}</TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>",
        xe(company),
        inner
    )
}

/// GST state names by GSTIN state code, as TallyPrime spells them.
pub fn state_name(code: &str) -> &'static str {
    match code {
        "01" => "Jammu & Kashmir", "02" => "Himachal Pradesh", "03" => "Punjab", "04" => "Chandigarh", "05" => "Uttarakhand",
        "06" => "Haryana", "07" => "Delhi", "08" => "Rajasthan", "09" => "Uttar Pradesh", "10" => "Bihar", "11" => "Sikkim",
        "12" => "Arunachal Pradesh", "13" => "Nagaland", "14" => "Manipur", "15" => "Mizoram", "16" => "Tripura", "17" => "Meghalaya",
        "18" => "Assam", "19" => "West Bengal", "20" => "Jharkhand", "21" => "Odisha", "22" => "Chhattisgarh", "23" => "Madhya Pradesh",
        "24" => "Gujarat", "26" => "Dadra & Nagar Haveli and Daman & Diu", "27" => "Maharashtra", "29" => "Karnataka", "30" => "Goa",
        "31" => "Lakshadweep", "32" => "Kerala", "33" => "Tamil Nadu", "34" => "Puducherry", "35" => "Andaman & Nicobar Islands",
        "36" => "Telangana", "37" => "Andhra Pradesh", "38" => "Ladakh", "97" => "Other Territory", _ => "",
    }
}

/// Party ledger with GST registration details and bill-wise on. Writes both the TallyPrime 3+ dated
/// lists (LEDGSTREGDETAILS, LEDMAILINGDETAILS) and the older single tags, so either release reads it.
pub fn party_master_xml(name: &str, parent: &str, gstin: &str, state_code: &str) -> String {
    let st = state_name(state_code);
    let reg = if gstin.is_empty() { "Unregistered/Consumer" } else { "Regular" };
    let g = if gstin.is_empty() { String::new() } else { format!("<PARTYGSTIN>{}</PARTYGSTIN>", xe(gstin)) };
    let gl = if gstin.is_empty() { String::new() } else { format!("<GSTIN>{}</GSTIN>", xe(gstin)) };
    format!(
        "<LEDGER NAME=\"{n}\" ACTION=\"Create\"><NAME.LIST><NAME>{n}</NAME></NAME.LIST><PARENT>{p}</PARENT><ISBILLWISEON>Yes</ISBILLWISEON><COUNTRYOFRESIDENCE>India</COUNTRYOFRESIDENCE><LEDSTATENAME>{st}</LEDSTATENAME><GSTREGISTRATIONTYPE>{reg}</GSTREGISTRATIONTYPE>{g}\
<LEDGSTREGDETAILS.LIST><APPLICABLEFROM>20170701</APPLICABLEFROM><GSTREGISTRATIONTYPE>{reg}</GSTREGISTRATIONTYPE><PLACEOFSUPPLY>{st}</PLACEOFSUPPLY>{gl}</LEDGSTREGDETAILS.LIST>\
<LEDMAILINGDETAILS.LIST><APPLICABLEFROM>20170701</APPLICABLEFROM><MAILINGNAME>{n}</MAILINGNAME><STATE>{st}</STATE><COUNTRY>India</COUNTRY></LEDMAILINGDETAILS.LIST></LEDGER>",
        n = xe(name),
        p = xe(parent),
        st = xe(st)
    )
}

// ---------------------------------------------------------------- builders

pub struct Cfg {
    pub fy: String,
    pub client_state: String,
    pub led: HashMap<String, String>,
}

impl Cfg {
    pub fn l(&self, k: &str) -> String {
        self.led.get(k).cloned().unwrap_or_default()
    }
    pub fn fy_range(&self) -> Option<(String, String)> {
        let y: i32 = self.fy.get(0..4)?.parse().ok()?;
        Some((format!("{y}-04-01"), format!("{}-03-31", y + 1)))
    }
}

pub struct Check {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone)]
pub struct DocIn {
    pub kind: String, // sales | purchase
    pub gstin: String,
    pub party: String,
    pub doc_no: String,
    pub doc_date: String,
    pub doc_type: String,
    pub pos: String,
    pub taxable: Paise,
    pub igst: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub cess: Paise,
    pub total: Paise,
    pub ledger: String,
    /// rate-wise plan from the bulk ledger map (P5); empty = one line with the default tax ledgers
    pub plan: Vec<crate::ledmap::MapLine>,
}

pub fn build_doc(d: &DocIn, cfg: &Cfg) -> (Option<Voucher>, Check) {
    let mut ck = Check { errors: vec![], warnings: vec![] };
    if d.party.trim().is_empty() {
        ck.errors.push("Party name is blank".into());
    }
    if d.ledger.trim().is_empty() {
        ck.errors.push(format!("{} ledger is blank", if d.kind == "sales" { "Sales" } else { "Purchase" }));
    }
    if let Some((a, b)) = cfg.fy_range() {
        if d.doc_date < a || d.doc_date > b {
            ck.errors.push(format!("Date {} is outside FY {}", d.doc_date, cfg.fy));
        }
    }
    if d.igst > 0 && (d.cgst > 0 || d.sgst > 0) {
        ck.errors.push("Both IGST and CGST/SGST charged on one document".into());
    }
    if (d.cgst - d.sgst).abs() > 1 {
        ck.errors.push(format!("CGST {} and SGST {} differ", money(d.cgst), money(d.sgst)));
    }
    if !d.gstin.is_empty() && !crate::parse::gstin_ok(&d.gstin) {
        ck.warnings.push(format!("GSTIN {} fails the check digit", d.gstin));
    }
    let other_state = if d.kind == "purchase" { d.gstin.get(0..2).unwrap_or("").to_string() } else { d.pos.clone() };
    if !other_state.is_empty() && !cfg.client_state.is_empty() {
        let inter = other_state != cfg.client_state;
        if inter && (d.cgst > 0 || d.sgst > 0) {
            ck.warnings.push("Inter-state document carries CGST/SGST".into());
        }
        if !inter && d.igst > 0 {
            ck.warnings.push("Intra-state document carries IGST".into());
        }
    }
    let computed = d.taxable + d.igst + d.cgst + d.sgst + d.cess;
    let diff = d.total - computed;
    if diff.abs() > 100 {
        ck.errors.push(format!("Invoice value {} differs from taxable + tax {} by {}", money(d.total), money(computed), money(diff)));
    }
    if !ck.errors.is_empty() {
        return (None, ck);
    }
    let total = computed + diff; // diff within ₹1 goes to round off
    // sign: +1 for an invoice/debit note that increases the document side, -1 for a credit note
    let s: i64 = if d.doc_type == "CRN" { -1 } else { 1 };
    let (vtype, party_dr, line_dr, tax_dr, tl) = if d.kind == "sales" {
        let vt = match d.doc_type.as_str() {
            "CRN" => "Credit Note",
            "DBN" => "Debit Note",
            _ => "Sales",
        };
        (vt, s, -s, -s, ("led_out_igst", "led_out_cgst", "led_out_sgst"))
    } else {
        let vt = match d.doc_type.as_str() {
            "CRN" => "Debit Note",
            _ => "Purchase",
        };
        (vt, -s, s, s, ("led_in_igst", "led_in_cgst", "led_in_sgst"))
    };
    let mut legs = vec![Leg { ledger: d.party.clone(), dr: party_dr * total, bill: Some(d.doc_no.clone()), cc: None }];
    if d.plan.is_empty() {
        legs.push(Leg { ledger: d.ledger.clone(), dr: line_dr * d.taxable, bill: None, cc: None });
        for (amt, key) in [(d.igst, tl.0), (d.cgst, tl.1), (d.sgst, tl.2), (d.cess, "led_cess")] {
            if amt != 0 {
                legs.push(Leg { ledger: cfg.l(key), dr: tax_dr * amt, bill: None, cc: None });
            }
        }
    } else {
        let p = &d.plan;
        let sum = p.iter().fold((0, 0, 0, 0, 0), |a, x| (a.0 + x.taxable, a.1 + x.igst, a.2 + x.cgst, a.3 + x.sgst, a.4 + x.cess));
        if sum != (d.taxable, d.igst, d.cgst, d.sgst, d.cess) {
            ck.errors.push("Rate-wise ledger plan no longer matches the document: apply the ledger map again (P5)".into());
            return (None, ck);
        }
        // one leg per ledger: lines of the same ledger are added together, in the order first seen
        let mut add = |ledger: String, amt: Paise| {
            if amt == 0 {
                return;
            }
            match legs.iter_mut().skip(1).find(|l| l.ledger.eq_ignore_ascii_case(&ledger)) {
                Some(l) => l.dr += amt,
                None => legs.push(Leg { ledger, dr: amt, bill: None, cc: None }),
            }
        };
        for x in p {
            if x.ledger.trim().is_empty() {
                ck.errors.push(format!("No ledger for the {}% {} line", x.rate, x.supply));
            }
            add(x.ledger.clone(), line_dr * x.taxable);
        }
        let pick = |own: &str, key: &str| if own.trim().is_empty() { cfg.l(key) } else { own.to_string() };
        for x in p {
            add(pick(&x.led_igst, tl.0), tax_dr * x.igst);
            add(pick(&x.led_cgst, tl.1), tax_dr * x.cgst);
            add(pick(&x.led_sgst, tl.2), tax_dr * x.sgst);
            add(pick(&x.led_cess, "led_cess"), tax_dr * x.cess);
        }
        if !ck.errors.is_empty() {
            return (None, ck);
        }
    }
    if diff != 0 {
        legs.push(Leg { ledger: cfg.l("led_roundoff"), dr: line_dr * diff, bill: None, cc: None });
    }
    let v = Voucher {
        vtype: vtype.into(),
        date: d.doc_date.clone(),
        number: if d.kind == "sales" { d.doc_no.clone() } else { String::new() },
        reference: d.doc_no.clone(),
        party: d.party.clone(),
        narration: format!("{} {} dt {} | GSTIN {} | via VoucherFlow", if d.kind == "sales" { "Inv" } else { "Supplier inv" }, d.doc_no, d.doc_date, if d.gstin.is_empty() { "-" } else { &d.gstin }),
        legs,
    };
    if v.balance() != 0 {
        ck.errors.push(format!("Voucher does not balance by {}", money(v.balance())));
        return (None, ck);
    }
    (Some(v), ck)
}

pub struct BankIn {
    pub account: String,
    pub date: String,
    pub narr: String,
    pub reference: String,
    pub debit: Paise,
    pub credit: Paise,
    pub ledger: String,
    pub vtype: String,
    /// split lines (ledger, amount, cost centre); empty when the row has one ledger
    pub splits: Vec<(String, Paise, String)>,
}

pub fn build_bank(b: &BankIn, cfg: &Cfg) -> (Option<Voucher>, Check) {
    let mut ck = Check { errors: vec![], warnings: vec![] };
    if b.splits.is_empty() && (b.ledger.is_empty() || b.ledger.eq_ignore_ascii_case("suspense") || b.ledger == "(Split)") {
        ck.errors.push("Ledger is Suspense or blank".into());
    }
    if !b.splits.is_empty() {
        let sum: Paise = b.splits.iter().map(|x| x.1).sum();
        if sum != b.debit.max(b.credit) {
            ck.errors.push(format!("Split lines add up to {} but the row is {}", money(sum), money(b.debit.max(b.credit))));
        }
        if b.splits.iter().any(|x| x.0.is_empty() || x.0.eq_ignore_ascii_case("suspense")) {
            ck.errors.push("A split line has no ledger".into());
        }
    }
    if b.account.is_empty() {
        ck.errors.push("Bank ledger name is blank".into());
    }
    if let Some((a, z)) = cfg.fy_range() {
        if b.date < a || b.date > z {
            ck.errors.push(format!("Date {} is outside FY {}", b.date, cfg.fy));
        }
    }
    if (b.debit > 0) == (b.credit > 0) {
        ck.errors.push("Row must have either a withdrawal or a deposit".into());
    }
    let vt = if b.vtype.is_empty() { if b.debit > 0 { "Payment" } else { "Receipt" } } else { b.vtype.as_str() };
    if vt == "Payment" && b.credit > 0 {
        ck.errors.push("A deposit cannot be a Payment voucher".into());
    }
    if vt == "Receipt" && b.debit > 0 {
        ck.errors.push("A withdrawal cannot be a Receipt voucher".into());
    }
    if !ck.errors.is_empty() {
        return (None, ck);
    }
    let amt = b.debit.max(b.credit);
    let sign = if b.debit > 0 { 1 } else { -1 };
    let mut others: Vec<Leg> = if b.splits.is_empty() {
        vec![Leg { ledger: b.ledger.clone(), dr: sign * amt, bill: None, cc: None }]
    } else {
        b.splits.iter().map(|(l, a, cc)| Leg { ledger: l.clone(), dr: sign * a, bill: None, cc: Some(cc.clone()).filter(|x| !x.is_empty()) }).collect()
    };
    let bank_leg = Leg { ledger: b.account.clone(), dr: -sign * amt, bill: None, cc: None };
    let legs = if b.debit > 0 {
        others.push(bank_leg);
        others
    } else {
        let mut v = vec![bank_leg];
        v.extend(others);
        v
    };
    let v = Voucher {
        vtype: vt.into(),
        date: b.date.clone(),
        number: String::new(),
        reference: b.reference.clone(),
        party: String::new(),
        narration: format!("{} | via VoucherFlow", b.narr),
        legs,
    };
    (Some(v), ck)
}

// ---------------------------------------------------------------- transport

#[derive(Debug, Default, serde::Serialize)]
pub struct Resp {
    pub created: i64,
    pub altered: i64,
    pub errors: i64,
    pub exceptions: i64,
    pub line_error: String,
    pub raw: String,
}

pub fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = bytes[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(bytes).to_string()
}

/// Tally answers only on this PC or the office network: loopback or a private IPv4 address.
pub fn host_allowed(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().map(|ip| ip.is_loopback() || ip.is_private()).unwrap_or(false)
}

/// Body as UTF-16LE with a byte-order mark. Tally's own default; some builds mis-read rupee signs
/// and Indian-language ledger names when sent UTF-8.
pub fn utf16le(body: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in body.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

pub fn post_raw(host: &str, port: &str, body: &str, timeout_s: u64, utf16: bool) -> Result<String, String> {
    if !host_allowed(host) {
        return Err("Tally host must be this PC or the office network".into());
    }
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).timeout(Duration::from_secs(timeout_s)).build();
    let req = agent.post(&format!("http://{host}:{port}"));
    let sent = if utf16 { req.set("Content-Type", "text/xml; charset=utf-16").send_bytes(&utf16le(body)) } else { req.set("Content-Type", "text/xml; charset=utf-8").send_string(body) };
    let resp = sent.map_err(|e| match &e {
        ureq::Error::Transport(t) if matches!(t.kind(), ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Dns) => format!("CONNECT: {e}"),
        _ => format!("{e}"),
    })?;
    let mut buf = vec![];
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).map_err(|e| e.to_string())?;
    Ok(decode(&buf))
}

fn tag_num(s: &str, tag: &str) -> i64 {
    let re = Regex::new(&format!("<{tag}>\\s*(-?\\d+)\\s*</{tag}>")).unwrap();
    re.captures(s).and_then(|c| c[1].parse().ok()).unwrap_or(0)
}

pub fn parse_resp(raw: &str) -> Resp {
    let le = Regex::new(r"(?s)<LINEERROR>(.*?)</LINEERROR>").unwrap();
    Resp {
        created: tag_num(raw, "CREATED"),
        altered: tag_num(raw, "ALTERED"),
        errors: tag_num(raw, "ERRORS"),
        exceptions: tag_num(raw, "EXCEPTIONS"),
        line_error: le.captures_iter(raw).map(|c| unxe(c[1].trim())).collect::<Vec<_>>().join("; "),
        raw: raw.chars().take(2000).collect(),
    }
}

fn collection_req(id: &str, typ: &str, fetch: &str, company: &str) -> String {
    let comp = if company.is_empty() { String::new() } else { format!("<SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>", xe(company)) };
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>{id}</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>{comp}</STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME=\"{id}\" ISMODIFY=\"No\"><TYPE>{typ}</TYPE><FETCH>{fetch}</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"
    )
}

pub fn companies(host: &str, port: &str, utf16: bool) -> Result<Vec<String>, String> {
    let raw = post_raw(host, port, &collection_req("VFCompanies", "Company", "NAME", ""), 15, utf16)?;
    let re = Regex::new(r#"<COMPANY NAME="([^"]+)""#).unwrap();
    let mut v: Vec<String> = re.captures_iter(&raw).map(|c| unxe(&c[1])).collect();
    v.dedup();
    Ok(v)
}

/// Ledgers in the company: (name, parent group, GSTIN). The GSTIN is empty for a ledger without one.
pub fn ledgers(host: &str, port: &str, company: &str, utf16: bool) -> Result<Vec<(String, String, String)>, String> {
    let raw = post_raw(host, port, &collection_req("VFLedgers", "Ledger", "NAME,PARENT,PARTYGSTIN,GSTREGISTRATIONNUMBER,LEDGSTREGDETAILS.LIST", company), 60, utf16)?;
    let re = Regex::new(r#"(?s)<LEDGER NAME="([^"]+)"[^>]*>(.*?)</LEDGER>"#).unwrap();
    let pr = Regex::new(r"<PARENT[^>]*>([^<]*)</PARENT>").unwrap();
    Ok(re
        .captures_iter(&raw)
        .map(|c| {
            let parent = pr.captures(&c[2]).map(|p| unxe(&p[1])).unwrap_or_default();
            (unxe(&c[1]), parent, ledger_gstin(&c[2]))
        })
        .collect())
}

/// The GSTIN inside one ledger's XML. TallyPrime keeps it in PARTYGSTIN, in GSTREGISTRATIONNUMBER (older
/// releases), or in LEDGSTREGDETAILS.LIST/GSTIN (release 3 and later). Only a GSTIN with a good check digit counts.
pub fn ledger_gstin(xml: &str) -> String {
    let re = Regex::new(r"<(?:PARTYGSTIN|GSTREGISTRATIONNUMBER|GSTIN)[^>]*>\s*([0-9A-Za-z]{15})\s*</").unwrap();
    let found = re.captures_iter(xml).map(|c| c[1].to_uppercase()).find(|g| crate::parse::gstin_ok(g));
    found.unwrap_or_default()
}

/// A voucher as Tally holds it, read back over XML.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct TallyVch {
    pub date: String,
    pub number: String,
    pub vtype: String,
    pub reference: String,
    pub narration: String,
    /// (ledger, amount in paise; Tally sign: negative = debit)
    pub entries: Vec<(String, Paise)>,
}

impl TallyVch {
    /// Debit total in paise.
    pub fn amount(&self) -> Paise {
        self.entries.iter().filter(|e| e.1 < 0).map(|e| -e.1).sum()
    }
}

/// Vouchers in a date range, read with an inline TDL collection. Voucher collections follow the
/// period in SVFROMDATE and SVTODATE; filtering is done here, not in TDL, to keep the request plain.
pub fn vouchers_req(company: &str, from: &str, to: &str) -> String {
    let comp = if company.is_empty() { String::new() } else { format!("<SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>", xe(company)) };
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>VFVouchers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>{comp}<SVFROMDATE>{f}</SVFROMDATE><SVTODATE>{t}</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME=\"VFVouchers\" ISMODIFY=\"No\"><TYPE>Voucher</TYPE><FETCH>Date, VoucherNumber, VoucherTypeName, Reference, Narration, AllLedgerEntries.LedgerName, AllLedgerEntries.Amount</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
        f = crate::parse::tally_date(from),
        t = crate::parse::tally_date(to)
    )
}

fn amt_tally(x: &str) -> Paise {
    crate::parse::amt(x.trim()).unwrap_or(0)
}

pub fn parse_vouchers(raw: &str) -> Vec<TallyVch> {
    let vr = Regex::new(r"(?s)<VOUCHER\b[^>]*>(.*?)</VOUCHER>").unwrap();
    let er = Regex::new(r"(?s)<(ALLLEDGERENTRIES|LEDGERENTRIES)\.LIST\b[^>]*>(.*?)</(ALLLEDGERENTRIES|LEDGERENTRIES)\.LIST>").unwrap();
    let tag = |s: &str, t: &str| Regex::new(&format!(r"(?s)<{t}\b[^>]*>(.*?)</{t}>")).unwrap().captures(s).map(|c| unxe(c[1].trim())).unwrap_or_default();
    vr.captures_iter(raw)
        .map(|c| {
            let body = &c[1];
            let head = er.replace_all(body, "");
            let d = tag(&head, "DATE");
            TallyVch {
                date: if d.len() == 8 { format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8]) } else { d },
                number: tag(&head, "VOUCHERNUMBER"),
                vtype: tag(&head, "VOUCHERTYPENAME"),
                reference: tag(&head, "REFERENCE"),
                narration: tag(&head, "NARRATION"),
                entries: er.captures_iter(body).map(|e| (tag(&e[2], "LEDGERNAME"), amt_tally(&tag(&e[2], "AMOUNT")))).collect(),
            }
        })
        .collect()
}

pub fn vouchers(host: &str, port: &str, company: &str, from: &str, to: &str, utf16: bool) -> Result<Vec<TallyVch>, String> {
    let raw = post_raw(host, port, &vouchers_req(company, from, to), 120, utf16)?;
    Ok(parse_vouchers(&raw))
}

/// Read-back match: same type, same debit total, and the same number, reference or narration.
pub fn find_voucher<'a>(list: &'a [TallyVch], v: &Voucher) -> Option<&'a TallyVch> {
    list.iter().find(|t| {
        t.date == v.date
            && t.vtype.eq_ignore_ascii_case(&v.vtype)
            && t.amount() == v.amount()
            && ((!v.number.is_empty() && t.number == v.number) || (!v.reference.is_empty() && t.reference == v.reference) || (!v.narration.is_empty() && t.narration == v.narration))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cfg() -> Cfg {
        let mut led = HashMap::new();
        for (k, v) in crate::db::META_DEFAULTS {
            led.insert(k.to_string(), v.to_string());
        }
        Cfg { fy: "2026-27".into(), client_state: "33".into(), led }
    }
    fn doc(kind: &str) -> DocIn {
        DocIn { kind: kind.into(), gstin: "33AABCS1429B1ZB".into(), party: "Shree Lakshmi Cotton".into(), doc_no: "SLC/101".into(), doc_date: "2026-04-18".into(), doc_type: "INV".into(), pos: "33".into(), taxable: 10000000, igst: 0, cgst: 900000, sgst: 900000, cess: 0, total: 11800000, ledger: "Purchases".into(), plan: vec![] }
    }
    #[test]
    fn purchase_balances_with_input_tax_debited() {
        let (v, ck) = build_doc(&doc("purchase"), &cfg());
        assert!(ck.errors.is_empty(), "{:?}", ck.errors);
        let v = v.unwrap();
        assert_eq!(v.balance(), 0);
        assert_eq!(v.vtype, "Purchase");
        let tax: Vec<&Leg> = v.legs.iter().filter(|l| l.ledger.starts_with("Input")).collect();
        assert!(tax.iter().all(|l| l.dr > 0), "input tax must be debited");
        assert!(v.legs[0].dr < 0, "supplier must be credited");
        let x = v.to_xml();
        assert!(x.contains("<LEDGERNAME>Input CGST</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-9000.00</AMOUNT>"));
    }
    #[test]
    fn sales_credit_note_reverses() {
        let mut d = doc("sales");
        d.doc_type = "CRN".into();
        d.ledger = "Sales".into();
        let (v, ck) = build_doc(&d, &cfg());
        assert!(ck.errors.is_empty());
        let v = v.unwrap();
        assert_eq!(v.vtype, "Credit Note");
        assert!(v.legs[0].dr < 0, "customer credited on a credit note");
        assert_eq!(v.balance(), 0);
    }
    #[test]
    fn round_off_within_one_rupee() {
        let mut d = doc("purchase");
        d.total = 11800040;
        let (v, ck) = build_doc(&d, &cfg());
        assert!(ck.errors.is_empty());
        let v = v.unwrap();
        assert_eq!(v.balance(), 0);
        assert!(v.legs.iter().any(|l| l.ledger == "Round Off" && l.dr == 40));
    }
    #[test]
    fn refuses_bad_documents() {
        let mut d = doc("purchase");
        d.total = 11900000;
        assert!(build_doc(&d, &cfg()).0.is_none());
        let mut d = doc("purchase");
        d.igst = 100;
        assert!(build_doc(&d, &cfg()).0.is_none());
        let mut d = doc("purchase");
        d.doc_date = "2026-03-31".into();
        assert!(build_doc(&d, &cfg()).0.is_none());
    }
    #[test]
    fn split_payment_has_one_line_per_division() {
        let cfg = Cfg { fy: "2026-27".into(), client_state: "33".into(), led: Default::default() };
        let mut b = BankIn { account: "HDFC Bank CA 4471".into(), date: "2026-04-12".into(), narr: "CHQ 1021 SHREE LAKSHMI".into(), reference: "1021".into(), debit: 10000000, credit: 0, ledger: "(Split)".into(), vtype: "Payment".into(), splits: vec![("Shree Lakshmi Cotton".into(), 6000000, "Spinning".into()), ("Shree Lakshmi Cotton".into(), 4000000, "Weaving".into())] };
        let (v, ck) = build_bank(&b, &cfg);
        assert!(ck.errors.is_empty(), "{:?}", ck.errors);
        let v = v.unwrap();
        assert_eq!(v.legs.len(), 3);
        assert_eq!(v.balance(), 0);
        let x = v.to_xml();
        assert!(x.contains("<COSTCENTREALLOCATIONS.LIST><NAME>Spinning</NAME><AMOUNT>-60000.00</AMOUNT>"));
        b.splits[1].1 = 3999999;
        assert!(!build_bank(&b, &cfg).1.errors.is_empty());
    }
    #[test]
    fn bank_payment() {
        let b = BankIn { account: "HDFC Bank CA 4471".into(), date: "2026-04-12".into(), narr: "UPI rent".into(), reference: "".into(), debit: 8500000, credit: 0, ledger: "Rent".into(), vtype: "Payment".into(), splits: vec![] };
        let (v, _) = build_bank(&b, &cfg());
        let v = v.unwrap();
        assert_eq!(v.balance(), 0);
        assert!(v.to_xml().contains("<LEDGERNAME>Rent</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-85000.00</AMOUNT>"));
    }
    #[test]
    fn response() {
        let r = parse_resp("<RESPONSE><CREATED>1</CREATED><ALTERED>0</ALTERED><ERRORS>0</ERRORS></RESPONSE>");
        assert_eq!((r.created, r.errors), (1, 0));
        let r = parse_resp("<RESPONSE><CREATED>0</CREATED><ERRORS>1</ERRORS><LINEERROR>Ledger &apos;X&apos; does not exist!</LINEERROR></RESPONSE>");
        assert_eq!(r.line_error, "Ledger 'X' does not exist!");
    }
    #[test]
    fn read_back_parses_collection() {
        let raw = "<ENVELOPE><BODY><DATA><COLLECTION><VOUCHER REMOTEID=\"x\" VCHTYPE=\"Purchase\"><DATE TYPE=\"Date\">20260418</DATE><VOUCHERTYPENAME>Purchase</VOUCHERTYPENAME><VOUCHERNUMBER>12</VOUCHERNUMBER><REFERENCE>SLC/101</REFERENCE><NARRATION>x</NARRATION><ALLLEDGERENTRIES.LIST><LEDGERNAME>Shree Lakshmi Cotton</LEDGERNAME><AMOUNT>118000.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Purchases</LEDGERNAME><AMOUNT>-100000.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Input CGST</LEDGERNAME><AMOUNT>-9000.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Input SGST</LEDGERNAME><AMOUNT>-9000.00</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
        let v = parse_vouchers(raw);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].date.as_str(), v[0].reference.as_str(), v[0].amount()), ("2026-04-18", "SLC/101", 11800000));
        let (mine, _) = build_doc(&doc("purchase"), &cfg());
        assert!(find_voucher(&v, &mine.unwrap()).is_some());
    }
    #[test]
    fn party_master_has_gst_details() {
        let x = party_master_xml("Gokul & Co", "Sundry Debtors", "33AAGFG1102N1ZR", "33");
        assert!(x.contains("<LEDSTATENAME>Tamil Nadu</LEDSTATENAME>") && x.contains("<GSTIN>33AAGFG1102N1ZR</GSTIN>") && x.contains("Gokul &amp; Co"));
        assert!(party_master_xml("Walk-in", "Sundry Debtors", "", "33").contains("Unregistered"));
    }
    #[test]
    fn golden_vouchers_unchanged() {
        // Golden files: the exact XML sent to Tally. A change here is a change in what reaches the books.
        let (p, _) = build_doc(&doc("purchase"), &cfg());
        let mut d = doc("sales");
        d.ledger = "Sales".into();
        d.doc_no = "MAC/0412".into();
        let (sv, _) = build_doc(&d, &cfg());
        let b = BankIn { account: "HDFC Bank CA 4471".into(), date: "2026-04-12".into(), narr: "UPI rent".into(), reference: "".into(), debit: 8500000, credit: 0, ledger: "Rent".into(), vtype: "Payment".into(), splits: vec![] };
        let (bv, _) = build_bank(&b, &cfg());
        for (name, x) in [("purchase", p.unwrap().to_xml()), ("sales", sv.unwrap().to_xml()), ("bank_payment", bv.unwrap().to_xml())] {
            let path = format!("{}/tests/golden/{name}.xml", env!("CARGO_MANIFEST_DIR"));
            match std::fs::read_to_string(&path) {
                Ok(g) => assert_eq!(g.trim(), x, "{name} voucher XML changed; review, then delete {path} to re-record"),
                Err(_) => std::fs::write(&path, &x).unwrap(),
            }
        }
    }
    #[test]
    fn host_check_is_strict() {
        for ok in ["localhost", "127.0.0.1", "192.168.1.20", "10.0.0.5", "172.16.4.1"] {
            assert!(host_allowed(ok), "{ok}");
        }
        for bad in ["10.evil.com", "172.217.1.1", "8.8.8.8", "tally.example.com", "192.168.1.20.nip.io"] {
            assert!(!host_allowed(bad), "{bad}");
        }
    }
    #[test]
    fn utf16_body_has_bom_and_round_trips() {
        let b = utf16le("<A>\u{20b9} 10</A>");
        assert_eq!(&b[..2], &[0xFF, 0xFE]);
        assert_eq!(decode(&b), "<A>\u{20b9} 10</A>");
    }
}
