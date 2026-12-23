//! Embeds the mod templates (`Quartermaster/templates/<id>/`) into the crate, so `qm new` and
//! the launcher's Mod Engine always carry the templates of the loader they ship with. Of the language
//! packs (`Quartermaster/languages/<code>/`) it embeds only the list and the checksums.
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

#[path = "src/pack_zip.rs"]
mod pack_zip;

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            files_under(&p, out);
        } else if p.is_file() {
            println!("cargo:rerun-if-changed={}", p.display());
            out.push(p);
        }
    }
}

/// The language packs in `languages/` are not built in: players download them. The program gets the
/// list of them, each with the size and SHA-256 of its zip, so only the packs made with this version
/// are taken from the release. The example for translators is built in, as `language_example.zip`;
/// only `qm language check` reads it, so the launcher's exe does not carry it.
fn offer_languages(manifest: &Path) {
    let root = manifest.join("..").join("..").join("languages");
    let mut files = Vec::new();
    files_under(&root, &mut files);
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .map(|r| {
            r.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    let mut code = String::from(
        "/// The language packs of this version's release: language.json, the zip's size and its SHA-256.\n\
         pub static OFFERED: &[(&str, u32, &str)] = &[\n",
    );
    for dir in dirs {
        let zip = pack_zip::zip_pack(&dir).unwrap_or_else(|e| panic!("languages: {e}"));
        if dir.file_name().is_some_and(|n| n == "example") {
            fs::write(out.join("language_example.zip"), zip)
                .unwrap_or_else(|e| panic!("language_example.zip: {e}"));
            continue;
        }
        let meta = fs::read_to_string(dir.join("language.json"))
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        let hash: String = Sha256::digest(&zip)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        code.push_str(&format!("    ({meta:?}, {}, {hash:?}),\n", zip.len()));
    }
    code.push_str("];\n");
    fs::write(out.join("languages_gen.rs"), code)
        .unwrap_or_else(|e| panic!("could not write languages_gen.rs: {e}"));
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    println!("cargo:rerun-if-changed=src/pack_zip.rs");
    offer_languages(&manifest);
    let root = manifest.join("..").join("..").join("templates");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut code = String::from(
        "/// A template's files, as (path with `/`, bytes).\n\
         pub type TemplateFiles = &'static [(&'static str, &'static [u8])];\n\
         /// Every template: its id and its files.\n\
         pub static EMBEDDED: &[(&str, TemplateFiles)] = &[\n",
    );
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .map(|r| {
            r.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    for dir in dirs {
        let id = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut files = Vec::new();
        files_under(&dir, &mut files);
        code.push_str(&format!("    ({id:?}, &[\n"));
        for f in files {
            let rel = f
                .strip_prefix(&dir)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            code.push_str(&format!(
                "        ({rel:?}, include_bytes!({:?})),\n",
                f.to_string_lossy()
            ));
        }
        code.push_str("    ]),\n");
    }
    code.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join("templates_gen.rs");
    fs::write(out, code).unwrap_or_else(|e| panic!("could not write templates_gen.rs: {e}"));
}
