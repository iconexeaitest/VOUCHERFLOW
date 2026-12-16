//! Secrets (AI keys, Zoho client secret and refresh token) live in Windows Credential Manager under
//! "VoucherFlow/<name>", never in a workspace or settings file. Outside Windows (tests) they live in memory,
//! or come from the environment variable VF_SECRET_<NAME>.

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    pub fn put(target: &str, secret: &str) -> Result<(), String> {
        let mut t = wide(target);
        let mut user = wide("VoucherFlow");
        let mut blob = secret.as_bytes().to_vec();
        // SAFETY: every pointer refers to a buffer that outlives the call; the struct is zeroed first.
        let ok = unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = t.as_mut_ptr();
            c.UserName = user.as_mut_ptr();
            c.CredentialBlobSize = blob.len() as u32;
            c.CredentialBlob = blob.as_mut_ptr();
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0)
        };
        if ok != 0 {
            Ok(())
        } else {
            Err("Windows Credential Manager refused to store the secret".into())
        }
    }
    pub fn get(target: &str) -> Option<String> {
        let t = wide(target);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW allocates *p on success; the blob is copied out before CredFree releases it.
        unsafe {
            if CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 || p.is_null() {
                return None;
            }
            let c = &*p;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            CredFree(p as *const core::ffi::c_void);
            String::from_utf8(bytes).ok()
        }
    }
    pub fn del(target: &str) {
        let t = wide(target);
        // SAFETY: plain call with a NUL-terminated wide string.
        unsafe {
            CredDeleteW(t.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static STORE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    pub fn put(target: &str, secret: &str) -> Result<(), String> {
        STORE.lock().unwrap().get_or_insert_with(HashMap::new).insert(target.into(), secret.into());
        Ok(())
    }
    pub fn get(target: &str) -> Option<String> {
        STORE.lock().unwrap().as_ref().and_then(|m| m.get(target).cloned())
    }
    pub fn del(target: &str) {
        if let Some(m) = STORE.lock().unwrap().as_mut() {
            m.remove(target);
        }
    }
}

fn target(name: &str) -> String {
    format!("VoucherFlow/{name}")
}

pub fn put(name: &str, secret: &str) -> Result<(), String> {
    if secret.trim().is_empty() {
        del(name);
        return Ok(());
    }
    imp::put(&target(name), secret.trim())
}

pub fn get(name: &str) -> Option<String> {
    std::env::var(format!("VF_SECRET_{}", name.to_uppercase().replace(['/', '-', ' '], "_"))).ok().filter(|v| !v.is_empty()).or_else(|| imp::get(&target(name)))
}

pub fn del(name: &str) {
    imp::del(&target(name))
}

pub fn has(name: &str) -> bool {
    get(name).is_some()
}
