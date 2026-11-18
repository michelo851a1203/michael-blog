//! Embeds every file in `static/` into the binary (so the Lambda zip is a single executable) and
//! computes a content hash per file for cache-busting URLs (`/static/app.js?v=<hash>`).
use std::{env, fs, path::Path};

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn main() {
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let dir = Path::new(&root).join("static");
    println!("cargo:rerun-if-changed=static");
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .expect("static/ directory missing - run `npm run build` in web/")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    entries.sort();

    let mut code = String::from("pub static FILES: &[EmbeddedFile] = &[\n");
    for name in &entries {
        let path = dir.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = fs::read(&path).unwrap();
        code.push_str(&format!(
            "    EmbeddedFile {{ name: {name:?}, bytes: include_bytes!({path:?}), hash: \"{:08x}\" }},\n",
            fnv1a(&bytes) as u32,
            path = path.display().to_string(),
        ));
    }
    code.push_str("];\n");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("embedded_assets.rs");
    fs::write(out, code).unwrap();
}
