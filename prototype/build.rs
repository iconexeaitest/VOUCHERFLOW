//! Inlines the fonts into ui/index.html so the app ships as one file with no network fetches.
use std::{env, fs, path::Path};

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if ch.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=ui");
    let mut html = fs::read_to_string("ui/index.html").expect("ui/index.html");
    for (k, f) in [("MONT", "Montserrat-var"), ("UB400", "Ubuntu-400"), ("UB500", "Ubuntu-500"), ("UB700", "Ubuntu-700"), ("UM400", "UbuntuMono-400"), ("UM700", "UbuntuMono-700")] {
        let bytes = fs::read(format!("ui/fonts/{f}.woff2")).expect("font file");
        html = html.replace(&format!("{{{{{k}}}}}"), &b64(&bytes));
    }
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("index.html");
    fs::write(out, html).unwrap();
    // Windows: the Tauri desktop shell (window, icon, version resource)
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        tauri_build::build();
    }
}
