//! Collects what the Lua runtimes say of their own functions (the comment each starts with), for
//! QM Engine's suggestions (`src/api.rs`).
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=src/patch");
    let mut files: Vec<_> = fs::read_dir("src/patch")
        .expect("src/patch")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with("_runtime.lua"))
        .collect();
    files.sort();
    let mut out = String::new();
    for f in files {
        let text = fs::read_to_string(f).expect("a runtime");
        for line in text.lines().take_while(|l| l.starts_with("--")) {
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }
    let to = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("api_docs.txt");
    fs::write(to, out).expect("api_docs.txt");
}
