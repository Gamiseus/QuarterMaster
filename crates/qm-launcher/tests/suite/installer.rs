//! The installer's language box (`installer/language.nsh`).
use std::path::Path;

/// `installer/languages.nsh` lists every pack in `languages/`. To write it again:
/// `UPDATE_BINDINGS=1 cargo test -p qm-launcher --test suite installer`.
#[test]
fn the_installer_lists_every_language() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut entries = String::new();
    let mut nearest = String::new();
    let mut exact = String::new();
    let mut words = Vec::new();
    // Pushed on a stack, so the last comes first.
    for o in qm_manager::languages::offered().iter().rev() {
        let (code, name) = (&o.meta.code, &o.meta.name);
        let texts = root
            .join("../../languages")
            .join(code)
            .join("launcher.json");
        let texts: serde_json::Value = std::fs::read_to_string(texts)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if let Some(word) = texts["settings.appearance_card.language"].as_str() {
            words.insert(0, word.to_string());
        }
        for text in [code, name] {
            assert!(
                !text.contains(['"', '$', '`']),
                "{text}: not for the installer"
            );
        }
        let base = code.split('-').next().unwrap();
        entries += &format!("  Push \"{code}\"\n  Push \"{name}\"\n");
        nearest += &format!(
            "  ${{If}} ${{BASE}} == \"{base}\"\n    StrCpy ${{OUT}} \"{code}\"\n  ${{EndIf}}\n"
        );
        exact += &format!(
            "  ${{If}} ${{LOCALE}} == \"{code}\"\n    StrCpy ${{OUT}} \"{code}\"\n  ${{EndIf}}\n"
        );
    }
    let text = format!(
        "; The language packs, for the box at the start of setup. Made from languages/ by\n\
         ; tests/suite/installer.rs; do not edit.\n\
         !define QM_LANGUAGE_WORDS \"{}\"\n\n\
         !macro QmLanguageEntries\n{entries}!macroend\n\n\
         ; The pack for Windows' language: LOCALE is \"zh-CN\", BASE is \"zh\".\n\
         !macro QmLanguageNearest LOCALE BASE OUT\n{nearest}{exact}!macroend\n",
        words.join(" / ")
    );
    let text = format!("\u{feff}{}", text.replace('\n', "\r\n"));
    let file = root.join("installer/languages.nsh");
    if std::env::var_os("UPDATE_BINDINGS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    let kept = std::fs::read_to_string(&file).unwrap_or_default();
    // Git may have changed the line endings.
    assert_eq!(
        kept.replace("\r\n", "\n"),
        text.replace("\r\n", "\n"),
        "installer/languages.nsh is out of date"
    );
}

/// Tauri puts a byte-order mark before these texts itself; NSIS stops at a second one.
#[test]
fn the_installers_texts_have_no_byte_order_mark() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("installer");
    for file in ["English.nsh", "SimpChinese.nsh"] {
        let bytes = std::fs::read(dir.join(file)).unwrap();
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "{file}");
    }
}
