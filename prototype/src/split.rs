//! One bank row split across several ledgers, each with an optional cost centre (division).
//! Example: one cheque to a vendor that three divisions share. The voucher carries one ledger
//! line per split; the bank line stays single. Splits can be saved as split rules, and the learner
//! proposes a split rule after three rows of the same counterparty are split the same way.
use crate::{es, i, qj, s, App};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct Line {
    pub ledger: String,
    pub amount: i64,
    pub cc: String,
}

pub fn lines(c: &Connection, bank_id: i64) -> Result<Vec<Line>, String> {
    Ok(qj(c, "SELECT ledger, amount, COALESCE(cc,'') cc FROM bank_split WHERE bank_id=?1 ORDER BY line", &[&bank_id])?
        .iter()
        .map(|r| Line { ledger: s(r, "ledger"), amount: i(r, "amount"), cc: s(r, "cc") })
        .collect())
}

/// Shares in basis points (1/100 of a per cent), the last line takes the rounding.
fn shares(ls: &[Line], total: i64) -> Vec<(String, i64, String)> {
    ls.iter().map(|l| (l.ledger.clone(), if total == 0 { 0 } else { (l.amount * 10000 + total / 2) / total }, l.cc.clone())).collect()
}

fn sig(sh: &[(String, i64, String)]) -> String {
    let mut v: Vec<String> = sh.iter().map(|(l, bp, cc)| format!("{}~{}~{bp}", l.to_uppercase(), cc.to_uppercase())).collect();
    v.sort();
    v.join("|")
}

/// Amounts from shares; the remainder goes to the last line so the total is exact.
pub fn amounts(total: i64, sh: &[(String, i64, String)]) -> Vec<Line> {
    let mut out: Vec<Line> = sh.iter().map(|(l, bp, cc)| Line { ledger: l.clone(), amount: total * bp / 10000, cc: cc.clone() }).collect();
    let used: i64 = out.iter().map(|l| l.amount).sum();
    if let Some(last) = out.last_mut() {
        last.amount += total - used;
    }
    out
}

fn write(c: &Connection, bank_id: i64, ls: &[Line]) -> Result<(), String> {
    c.execute("DELETE FROM bank_split WHERE bank_id=?1", [bank_id]).map_err(es)?;
    for (n, l) in ls.iter().enumerate() {
        c.execute("INSERT INTO bank_split(bank_id,line,ledger,amount,cc) VALUES(?1,?2,?3,?4,?5)", params![bank_id, n as i64 + 1, l.ledger, l.amount, l.cc]).map_err(es)?;
    }
    Ok(())
}

fn row(c: &Connection, id: i64) -> Result<Value, String> {
    qj(c, "SELECT * FROM bank WHERE id=?1", &[&id])?.pop().ok_or_else(|| "Bank row not found".to_string())
}

const DONE: &[&str] = &["posted", "exported", "confirmed_posted", "unknown", "paired"];

/// Save a person's split. Lines must be two or more and add up to the row amount to the paisa.
pub fn save(app: &App, b: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let id = i(b, "id");
    let r = row(c, id)?;
    if DONE.contains(&s(&r, "status").as_str()) {
        return Err(format!("Row #{id} is {}: a split cannot change it now", s(&r, "status")));
    }
    let total = i(&r, "debit").max(i(&r, "credit"));
    let mut ls = vec![];
    for l in b.get("lines").and_then(|x| x.as_array()).cloned().unwrap_or_default() {
        let ledger = s(&l, "ledger").trim().to_string();
        let amount = crate::parse::amt(&s(&l, "amount")).or_else(|| l.get("amount").and_then(|x| x.as_f64()).map(|f| (f * 100.0).round() as i64)).unwrap_or(0);
        if ledger.is_empty() && amount == 0 {
            continue;
        }
        if ledger.is_empty() || ledger.eq_ignore_ascii_case("suspense") {
            return Err("Each split line needs a ledger other than Suspense".into());
        }
        if amount <= 0 {
            return Err(format!("Amount for {ledger} must be more than zero"));
        }
        ls.push(Line { ledger, amount, cc: s(&l, "cc").trim().to_string() });
    }
    if ls.len() < 2 {
        return Err("A split needs two or more lines".into());
    }
    let sum: i64 = ls.iter().map(|l| l.amount).sum();
    if sum != total {
        return Err(format!("The lines add up to {} but the row is {}: difference {}", crate::money(sum), crate::money(total), crate::money(total - sum)));
    }
    write(c, id, &ls)?;
    c.execute("UPDATE bank SET ledger='(Split)', basis='User split', rule_id=NULL WHERE id=?1", [id]).map_err(es)?;
    let key = crate::classify::memory_key(&s(&r, "narr"));
    let dir = if i(&r, "debit") > 0 { "Dr" } else { "Cr" };
    let sh = shares(&ls, total);
    let lines_json = json!(sh.iter().map(|(l, bp, cc)| json!([l, bp, cc])).collect::<Vec<_>>()).to_string();
    c.execute("INSERT INTO split_seen(ts,actor,bank_id,key,direction,sig,lines) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![crate::db::now(), app.actor, id, key, dir, sig(&sh), lines_json]).map_err(es)?;
    let mut made_rule = false;
    if b.get("rule").and_then(|x| x.as_bool()).unwrap_or(false) && !key.is_empty() {
        c.execute("UPDATE split_rule SET active=0, status='replaced' WHERE key=?1 AND direction=?2 AND active=1", params![key, dir]).map_err(es)?;
        c.execute("INSERT INTO split_rule(key,direction,lines,active,origin,status,support,created) VALUES(?1,?2,?3,1,'user','approved',1,?4)", params![key, dir, lines_json, crate::db::now()]).map_err(es)?;
        made_rule = true;
    }
    let proposed = learn(c)?;
    app.audit("bank.split", &format!("row #{id} split into {} line(s){}", ls.len(), if made_rule { "; saved as split rule" } else { "" }))?;
    let applied = if made_rule { apply_rules(c)? } else { 0 };
    Ok(json!({"lines": ls.len(), "rule": made_rule, "proposed": proposed, "applied": applied}))
}

pub fn clear(app: &App, id: i64) -> Result<Value, String> {
    let c = app.c()?;
    let r = row(c, id)?;
    if DONE.contains(&s(&r, "status").as_str()) {
        return Err(format!("Row #{id} is {}: the split cannot be removed now", s(&r, "status")));
    }
    c.execute("DELETE FROM bank_split WHERE bank_id=?1", [id]).map_err(es)?;
    c.execute("UPDATE bank SET ledger='Suspense', basis='Unmatched' WHERE id=?1", [id]).map_err(es)?;
    app.audit("bank.split_removed", &format!("row #{id}"))?;
    Ok(json!({"ok": true}))
}

/// Three or more rows of the same counterparty and direction split in the same shares become a
/// split proposal. A person approves it in L2.
pub fn learn(c: &Connection) -> Result<i64, String> {
    let rows = qj(c, "SELECT key, direction, sig, MAX(lines) lines, COUNT(DISTINCT bank_id) n FROM split_seen WHERE key<>'' GROUP BY 1,2,3 HAVING n>=3", &[])?;
    let mut made = 0;
    for r in rows {
        let exists: i64 = c
            .query_row("SELECT COUNT(*) FROM split_rule WHERE key=?1 AND direction=?2 AND lines=?3", params![s(&r, "key"), s(&r, "direction"), s(&r, "lines")], |x| x.get(0))
            .map_err(es)?;
        if exists == 0 {
            c.execute("INSERT INTO split_rule(key,direction,lines,active,origin,status,support,created) VALUES(?1,?2,?3,0,'learner','open',?4,?5)", params![s(&r, "key"), s(&r, "direction"), s(&r, "lines"), i(&r, "n"), crate::db::now()]).map_err(es)?;
            made += 1;
        } else {
            c.execute("UPDATE split_rule SET support=?4 WHERE key=?1 AND direction=?2 AND lines=?3 AND status='open'", params![s(&r, "key"), s(&r, "direction"), s(&r, "lines"), i(&r, "n")]).map_err(es)?;
        }
    }
    Ok(made)
}

/// Apply active split rules to rows that a person has not decided and that are not posted.
pub fn apply_rules(c: &Connection) -> Result<i64, String> {
    let rules = qj(c, "SELECT id, key, direction, lines FROM split_rule WHERE active=1", &[])?;
    if rules.is_empty() {
        return Ok(0);
    }
    let rows = qj(c, "SELECT id, narr, debit, credit FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted','unknown','paired') AND basis NOT IN ('User','User split')", &[])?;
    let mut n = 0;
    for r in rows {
        let key = crate::classify::memory_key(&s(&r, "narr"));
        let dir = if i(&r, "debit") > 0 { "Dr" } else { "Cr" };
        if let Some(rule) = rules.iter().find(|x| s(x, "key") == key && s(x, "direction") == dir) {
            let sh: Vec<(String, i64, String)> = serde_json::from_str::<Vec<(String, i64, String)>>(&s(rule, "lines")).map_err(es)?;
            let ls = amounts(i(&r, "debit").max(i(&r, "credit")), &sh);
            write(c, i(&r, "id"), &ls)?;
            c.execute("UPDATE bank SET ledger='(Split)', basis=?1, rule_id=NULL WHERE id=?2", params![format!("Split rule #{}", i(rule, "id")), i(&r, "id")]).map_err(es)?;
            n += 1;
        }
    }
    Ok(n)
}

pub fn decide(app: &App, id: i64, approve: bool) -> Result<Value, String> {
    let c = app.c()?;
    let r = qj(c, "SELECT * FROM split_rule WHERE id=?1", &[&id])?.pop().ok_or("Split proposal not found")?;
    if approve {
        c.execute("UPDATE split_rule SET active=0, status='replaced' WHERE key=?1 AND direction=?2 AND active=1", params![s(&r, "key"), s(&r, "direction")]).map_err(es)?;
        c.execute("UPDATE split_rule SET active=1, status='approved' WHERE id=?1", [id]).map_err(es)?;
    } else {
        c.execute("UPDATE split_rule SET active=0, status=?2 WHERE id=?1", params![id, if s(&r, "status") == "open" { "rejected" } else { "off" }]).map_err(es)?;
    }
    let n = if approve { apply_rules(c)? } else { 0 };
    app.audit("split_rule.decide", &format!("split rule #{id} {}", if approve { "approved" } else { "switched off" }))?;
    Ok(json!({"applied": n}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shares_round_trip_exact_to_the_paisa() {
        let ls = vec![Line { ledger: "Rent".into(), amount: 33333, cc: "Div A".into() }, Line { ledger: "Rent".into(), amount: 66667, cc: "Div B".into() }];
        let sh = shares(&ls, 100000);
        assert_eq!(sh[0].1 + sh[1].1, 10000);
        for total in [1, 99, 100000, 123456789] {
            let out = amounts(total, &sh);
            assert_eq!(out.iter().map(|l| l.amount).sum::<i64>(), total);
        }
        assert_eq!(sig(&sh), sig(&[sh[1].clone(), sh[0].clone()]));
    }
}
