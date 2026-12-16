//! Income-tax references for auditor flags: the Income-tax Act, 2025 (in force from 01-04-2026,
//! tax year 2026-27 onwards), with the Income-tax Act, 1961 section for quick reference during the
//! transition. Flags lead with a plain label (e.g. "TDS prof fee 10%") so they read the same under
//! both Acts. Serial numbers of the section 393(1) table are taken from published crosswalks:
//! check them against the enacted text and change this one table if a number differs.

pub struct Ref {
    pub key: &'static str,
    /// short label used in flags and reports
    pub label: &'static str,
    /// Income-tax Act, 2025
    pub act2025: &'static str,
    /// Income-tax Act, 1961 (transition reference)
    pub act1961: &'static str,
    pub rate: &'static str,
    pub threshold: &'static str,
}

pub const REFS: &[Ref] = &[
    Ref { key: "tds_contract", label: "TDS contractors", act2025: "s.393(1) Table Sl. 6(i)", act1961: "194C", rate: "1% individual/HUF, 2% others", threshold: "30,000 single; 1,00,000 in the year" },
    Ref { key: "tds_prof10", label: "TDS prof fee 10%", act2025: "s.393(1) Table Sl. 6(iii)", act1961: "194J(b)", rate: "10% (professional services, director fees, royalty)", threshold: "50,000 in the year (director fees: nil)" },
    Ref { key: "tds_prof2", label: "TDS prof fee 2%", act2025: "s.393(1) Table Sl. 6(iii)", act1961: "194J(a)", rate: "2% (technical services, call centre)", threshold: "50,000 in the year" },
    Ref { key: "tds_rent10", label: "TDS rent 10%", act2025: "s.393(1) Table Sl. 2(ii)", act1961: "194-I(b)", rate: "10% (land, building, furniture)", threshold: "50,000 a month" },
    Ref { key: "tds_rent2", label: "TDS rent 2%", act2025: "s.393(1) Table Sl. 2(ii)", act1961: "194-I(a)", rate: "2% (plant, machinery, equipment)", threshold: "50,000 a month" },
    Ref { key: "tds_comm", label: "TDS commission 2%", act2025: "s.393(1) Table Sl. 1(ii)", act1961: "194H", rate: "2%", threshold: "20,000 in the year" },
    Ref { key: "cash_exp", label: "Cash expense limit", act2025: "s.36(4)", act1961: "40A(3)", rate: "Expense disallowed", threshold: "10,000 to one person in a day (35,000 for goods carriage)" },
    Ref { key: "cash_rcpt", label: "Cash receipt limit", act2025: "s.186", act1961: "269ST", rate: "Penalty equal to the receipt", threshold: "2,00,000 or more" },
    Ref { key: "cash_loan", label: "Cash loan or deposit", act2025: "s.185", act1961: "269SS", rate: "Penalty equal to the loan or deposit", threshold: "20,000 or more" },
];

pub fn get(key: &str) -> &'static Ref {
    REFS.iter().find(|r| r.key == key).expect("known reference key")
}

/// "TDS prof fee 10%: IT Act 2025 s.393(1) Table Sl. 6(iii) (old 194J(b))"
pub fn cite(key: &str) -> String {
    let r = get(key);
    format!("{}: IT Act 2025 {} (old {})", r.label, r.act2025, r.act1961)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_ref_has_both_acts() {
        for r in super::REFS {
            assert!(!r.act2025.is_empty() && !r.act1961.is_empty() && !r.label.is_empty());
        }
        assert_eq!(super::cite("tds_contract"), "TDS contractors: IT Act 2025 s.393(1) Table Sl. 6(i) (old 194C)");
    }
}
