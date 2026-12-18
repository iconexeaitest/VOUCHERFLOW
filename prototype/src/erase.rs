//! Client erasure under the DPDP Act, 2023 (s.8(7) and s.12(3)): a Data Fiduciary erases personal data when the
//! purpose is over, unless a law needs it kept. Books and working papers often must be kept (for example
//! eight years for books of account under the Companies Act, 2013 s.128(5), and the Income-tax Act's
//! retention rules), so erasure asks the operator to confirm that no retention period still applies.
//!
//! What goes: the workspace file (and its -wal and -shm files), the client's outbox, inbox, portal inbox and
//! backups, its entry in client_folders.json, its cross-client patterns in the firm store, and its name in the
//! firm log. What stays: one line in the firm log with a hash of the file name, the counts, who and when —
//! a record that erasure happened, with no personal data. GSTIN names fetched from the portal stay in the firm
//! table: they are public registration data shared by all clients.

use crate::{db, es, firm, App};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn stem(file: &str) -> String {
    file.trim_end_matches(".vfw").to_string()
}

/// A plain file name only: no folder, no drive, and a stem that cannot point at the shared folders
/// (".vfw" or "..vfw" would name the whole outbox; "a.vfw.vfw" would name client "a").
fn valid_file(file: &str) -> bool {
    let st = stem(file);
    !file.contains(['/', '\\', ':']) && file.ends_with(".vfw") && !st.is_empty() && !st.starts_with('.') && st.len() + 4 == file.len()
}

/// Every path that belongs to this client. Only paths that exist are listed.
fn paths(app: &App, file: &str) -> Vec<PathBuf> {
    let ws = app.ws_path(file);
    let root = app.client_folders().get(file).map(PathBuf::from).unwrap_or_else(|| app.dir.clone());
    let st = stem(file);
    let mut v = vec![ws.clone(), PathBuf::from(format!("{}-wal", ws.display())), PathBuf::from(format!("{}-shm", ws.display()))];
    for sub in ["outbox", "inbox", "portal_inbox", "backups"] {
        v.push(root.join(sub).join(&st));
    }
    v.retain(|p| p.exists());
    v
}

fn size(p: &Path) -> u64 {
    if p.is_dir() {
        std::fs::read_dir(p).map(|r| r.flatten().map(|e| size(&e.path())).sum()).unwrap_or(0)
    } else {
        p.metadata().map(|m| m.len()).unwrap_or(0)
    }
}

/// What erasure would remove, and what the workspace says about retention (signed-off periods, posted vouchers).
pub fn preview(app: &App, file: &str) -> Result<Value, String> {
    if !valid_file(file) {
        return Err("Not a workspace file name".into());
    }
    let ws = app.ws_path(file);
    if !ws.exists() {
        return Err(format!("{file} is not at {}", ws.display()));
    }
    let c = db::open(&ws).map_err(es)?;
    let name = db::meta_get(&c, "client_name");
    let fy = db::meta_get(&c, "fy");
    let n = |q: &str| -> i64 { c.query_row(q, [], |x| x.get(0)).unwrap_or(0) };
    let signed = crate::qj(&c, "SELECT ts, preparer, reviewer, period_to, locked FROM signoff ORDER BY id", &[]).unwrap_or_default();
    let posted = n("SELECT COUNT(*) FROM posting WHERE status IN ('posted','confirmed_posted')");
    drop(c);
    let list: Vec<Value> = paths(app, file).iter().map(|p| json!({"path": p.display().to_string(), "bytes": size(p), "folder": p.is_dir()})).collect();
    let fp = firm::open().ok().and_then(|f| f.query_row("SELECT COUNT(*) FROM gseen WHERE client=?1", [firm::client_tag(file)], |x| x.get::<_, i64>(0)).ok()).unwrap_or(0);
    Ok(json!({"file": file, "name": name, "fy": fy, "paths": list, "firm_patterns": fp, "signoffs": signed, "posted_vouchers": posted,
        "retention_note": "Books of account and working papers may have to be kept for a period set by law (for example eight years under the Companies Act, 2013 s.128(5)). Erase only when no such period applies, or after it ends. Make a backup elsewhere first if the firm must keep one."}))
}

/// Erases the client. The operator must type the client's name (or the file name) and confirm retention.
pub fn erase(app: &mut App, b: &Value) -> Result<Value, String> {
    let file = crate::s(b, "file");
    let p = preview(app, &file)?;
    let name = crate::s(&p, "name");
    let typed = crate::s(b, "confirm");
    if typed.trim().is_empty() || !(typed.trim().eq_ignore_ascii_case(name.trim()) || typed.trim() == file) {
        return Err("Type the client's name exactly as shown to confirm erasure".into());
    }
    if !b.get("retention_ok").and_then(|x| x.as_bool()).unwrap_or(false) {
        return Err("Confirm that no retention period under law still applies to this client's records".into());
    }
    if app.file == file {
        app.conn = None;
        app.file.clear();
    }
    let mut removed = 0;
    let mut bytes = 0u64;
    for p in paths(app, &file) {
        bytes += size(&p);
        let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        r.map_err(|e| format!("Could not remove {}: {e}. Close any program that has it open, then try again.", p.display()))?;
        removed += 1;
    }
    let mut f = app.client_folders();
    if f.remove(&file).is_some() {
        std::fs::write(app.dir.join("client_folders.json"), serde_json::to_string_pretty(&f).map_err(es)?).map_err(es)?;
    }
    let last = app.dir.join("last_client");
    if std::fs::read_to_string(&last).map(|t| t.trim() == file).unwrap_or(false) {
        std::fs::remove_file(&last).ok();
    }
    let patterns = firm::erase_client(&file, &name)?;
    let tag = firm::client_tag(&file);
    let when = db::now();
    firm::glog_add(&app.actor, "client.erase", &format!("client {tag}: {removed} file(s) or folder(s), {bytes} bytes, {patterns} firm pattern(s) erased; retention confirmed by the operator"))?;
    Ok(json!({"erased": true, "certificate": {"client_tag": tag, "erased_at": when, "erased_by": app.actor, "items": removed, "bytes": bytes, "firm_patterns": patterns,
        "statement": "The client's workspace, folders and firm-store patterns were deleted from this PC. Backups held elsewhere (other PCs, drives, e-mail) are not reached by this action."}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_names() {
        assert!(valid_file("alpha_traders_202627.vfw"));
        for bad in [".vfw", "..vfw", "a.vfw.vfw", "../a.vfw", "a\\b.vfw", "C:a.vfw", "a.db", ".hidden.vfw"] {
            assert!(!valid_file(bad), "{bad}");
        }
    }
}
