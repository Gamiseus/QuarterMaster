//! A language pack's folder as the zip players download. build.rs includes this file too: it takes
//! the checksum the launcher expects, so both must make the same bytes.
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files_under(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// The files of `dir`, sorted and with one date: the same files give the same zip.
pub fn zip_pack(dir: &Path) -> Result<Vec<u8>, String> {
    let fail = |e: String| format!("{}: {e}", dir.display());
    let mut files = Vec::new();
    files_under(dir, &mut files).map_err(|e| fail(e.to_string()))?;
    let mut named: Vec<(String, PathBuf)> = files
        .into_iter()
        .filter_map(|f| {
            let rel = f
                .strip_prefix(dir)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            Some((rel, f))
        })
        .collect();
    named.sort();
    let options = zip::write::SimpleFileOptions::default()
        .last_modified_time(zip::DateTime::default())
        .compression_level(Some(9));
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (rel, path) in named {
        let bytes = std::fs::read(&path).map_err(|e| fail(e.to_string()))?;
        zip.start_file(rel, options)
            .map_err(|e| fail(e.to_string()))?;
        zip.write_all(&bytes).map_err(|e| fail(e.to_string()))?;
    }
    let done = zip.finish().map_err(|e| fail(e.to_string()))?;
    Ok(done.into_inner())
}
