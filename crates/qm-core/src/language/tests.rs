//! Language packs: what a pack may hold, what the runtime shows, and what turns achievements off.
use super::*;
use crate::compile::LuaCompiler;

const META: &str = r#"{"format":1,"code":"de","name":"Deutsch","version":"1.0.0"}"#;

/// A font file as far as `check_font` looks: one table, inside the file.
fn font() -> Vec<u8> {
    let mut b = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    b.extend_from_slice(b"cmap");
    b.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 4]);
    b.extend_from_slice(&[1, 2, 3, 4]);
    b
}

fn pack(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    dir
}

fn write(dir: &Path, files: &[(&str, &[u8])]) {
    for (name, bytes) in files {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
}

fn load(files: &[(&str, &[u8])]) -> Result<Pack, String> {
    Pack::load(pack(files).path())
}

fn entry(en: &str, text: &str) -> Entry {
    Entry {
        en: en.into(),
        text: text.into(),
        ..Entry::default()
    }
}

// ---------------------------------------------------------------- what a pack may hold

#[test]
fn a_pack_loads() {
    let font = font();
    let p = load(&[
        ("language.json", META.as_bytes()),
        (
            "game.json",
            br#"{"OPTIONS":"OPTIONEN","{1#} men lost":"{1} Mann verloren","SQUAD":""}"#,
        ),
        (
            "launcher.json",
            br#"{"common.ok":"OK","n":{"one":"{count} Mod","other":"{count} Mods"}}"#,
        ),
        ("mods/Example_Mod.json", br#"{"Hello":"Hallo"}"#),
        ("fonts/Some-Font.ttf", &font),
        ("fonts/Some-Font.txt", b"licence"),
    ])
    .unwrap();
    assert_eq!(p.meta.code, "de");
    assert_eq!(p.game.len(), 2, "an empty translation is not an entry");
    assert_eq!(p.mods["example_mod"], vec![entry("Hello", "Hallo")]);
    assert_eq!(p.fonts.len(), 1);
    assert!(p.left_out.is_empty(), "{:?}", p.left_out);
}

// ---------------------------------------------------------------- the runtime

fn compiler() -> Option<LuaCompiler> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    [qm_schema::dev_game!(), root.join("../../game")]
        .iter()
        .find_map(|d| LuaCompiler::find(d))
        .and_then(|p| LuaCompiler::load(&p).ok())
}

/// `bytes` as a Lua string literal, for the test's own chunk.
fn lua(bytes: &[u8]) -> String {
    let mut s = String::from("\"");
    for b in bytes {
        s.push_str(&format!("\\{b:03}"));
    }
    s + "\""
}

/// LÖVE as far as the runtime uses it: what is drawn is kept in `drawn`, a letter is 10 wide.
const LOVE: &str = r#"
drawn = {}
local F = {}
F.__index = {
  getWidth = function(self, t) local n = 0 for _ in tostring(t):gmatch("[%z\1-\127\194-\244][\128-\191]*") do n = n + 10 end return n end,
  getWrap = function(self, t, w) return w, { t } end,
  setFallbacks = function(self, ...) self.extra = { ... } end,
}
local function font(a, size, dpi) return setmetatable({ from = a, size = size, dpi = dpi }, F) end
local current = font("default", 12)
love = { filesystem = { newFileData = function(bytes, name) return { bytes = bytes, name = name } end }, graphics = {
  newFont = function(a, b, hinting, dpi) return font(a, b or a, dpi) end,
  getFont = function() return current end,
  setFont = function(f) current = f end,
  print = function(t, ...) drawn[#drawn + 1] = t end,
  printf = function(t, ...) drawn[#drawn + 1] = t end,
  newText = function(f, t) drawn[#drawn + 1] = t return {} end,
} }
g = love.graphics
function last() return drawn[#drawn] end
function show(t) g.print(t, 0, 0) return last() end
function eq(got, want) if got ~= want then error("got " .. tostring(got) .. ", want " .. tostring(want), 2) end end
"#;

/// Runs `test` with the runtime on, over a pack of these entries.
fn run_as(code: &str, modded: bool, entries: &[Entry], test: &str) {
    let Some(c) = compiler() else {
        eprintln!("lua51.dll not found; skipped");
        return;
    };
    let meta = PackMeta {
        code: code.into(),
        ..PackMeta::default()
    };
    let (packed, _) = pack_entries(&meta, code.starts_with("zh"), &[entries]);
    let chunk = format!(
        "{LOVE}\nlocal before = {{}} for k in pairs(_G) do before[k] = true end\n\
         api = assert(loadstring({}, \"=[qm language]\"))({}, {modded}, {})\n\
         new = {{}} for k in pairs(_G) do if not before[k] and k ~= \"api\" and k ~= \"new\" then new[#new + 1] = k end end\n\
         {test}\nreturn \"ok\"",
        lua(LANGUAGE_RUNTIME.as_bytes()),
        lua(&packed),
        lua(b"font bytes"),
    );
    assert_eq!(c.run_chunk("language_test", &chunk), Ok(Some("ok".into())));
}

fn run(entries: &[(&str, &str)], test: &str) {
    let entries: Vec<Entry> = entries.iter().map(|(a, b)| entry(a, b)).collect();
    for e in &entries {
        assert_eq!(check_entry(e), Ok(()), "{}", e.en);
    }
    run_as("de", false, &entries, test);
}

#[test]
fn templates_put_their_values_back() {
    run(
        &[
            ("{1} picked up by {2}", "{2} hebt {1} auf"),
            ("a frag grenade", "eine Granate"),
            ("{1} killed", "{1} gefallen"),
            ("{1#} killed", "{1} Gefallene"),
            ("J. Green killed", "Der arme J. Green"),
            ("{1#}/{2#} in {3#}s", "{1} von {2} in {3} Sek."),
            ("Gain {1#}% speed", "{1}% schneller"),
        ],
        r#"
eq(show("a frag grenade picked up by J. Green"), "J. Green hebt eine Granate auf")
eq(show("%d %s picked up by \\1"), "\\1 hebt %d %s auf")
-- The one with the most text of its own wins; then a number before any text.
eq(show("J. Green killed"), "Der arme J. Green")
eq(show("K. White killed"), "K. White gefallen")
eq(show("12 killed"), "12 Gefallene")
eq(show("3/5 in 60s"), "3 von 5 in 60 Sek.")
eq(show("x/5 in 60s"), "x/5 in 60s")
eq(show("Gain 20% speed"), "20% schneller")
eq(show(" picked up by J. Green"), " picked up by J. Green")
eq(show("a\nb killed"), "a\nb gefallen")
"#,
    );
}

// ---------------------------------------------------------------- mods, and whose text wins

#[test]
fn a_mod_brings_its_own_and_cannot_change_the_games() {
    let root = tempfile::tempdir().unwrap();
    let mods = root.path().join("Mods");
    write(
        &mods,
        &[
            ("qm/language/language.json", META.as_bytes()),
            ("qm/language/game.json", br#"{"SQUAD":"TRUPP","Options menu":"Optionen"}"#),
            ("qm/language/mods/moda.json", br#"{"Mod text":"vom Paket","More":"Mehr"}"#),
            ("qm/language/mods/other.json", br#"{"Not loaded":"nicht da"}"#),
            ("ModA/languages/de.json", br#"{"SQUAD":"falsch","Squad":"falsch","OPTIONS  MENU":"falsch","Mod text":"vom Mod"}"#),
            ("ModB/languages/de.json", b"broken"),
        ],
    );
    let list = [
        ("moda".to_string(), mods.join("ModA")),
        ("modb".to_string(), mods.join("ModB")),
    ];
    let (ready, report) = ready(&mods, "de", &list);
    let packed = String::from_utf8(ready.unwrap().packed).unwrap();
    assert!(packed.contains("5:SQUAD5:TRUPP"), "{packed}");
    assert!(!packed.contains("falsch"), "the game's text is the pack's");
    assert!(
        packed.contains("vom Mod") && !packed.contains("vom Paket"),
        "the mod's own first"
    );
    assert!(packed.contains("Mehr") && !packed.contains("nicht da"));
    assert_eq!(report.entries, 4);
    assert!(
        report.left_out.iter().any(|l| l.starts_with("modb:")),
        "{report:?}"
    );

    // A zipped mod brings its own as well, wherever its folder is in the zip.
    for top in ["", "ModC/"] {
        use std::io::Write as _;
        let path = mods.join("ModC.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let file = zip::write::SimpleFileOptions::default();
        for (name, text) in [
            (
                "mod.json",
                r#"{"id": "modc", "name": "C", "version": "1.0.0"}"#,
            ),
            ("languages/de.json", r#"{"Zip text":"aus der Zip"}"#),
        ] {
            zip.start_file(format!("{top}{name}"), file).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let (ready, _) = super::ready(&mods, "de", &[("modc".to_string(), path)]);
        let packed = String::from_utf8(ready.unwrap().packed).unwrap();
        assert!(packed.contains("aus der Zip"), "{top}");
    }

    let (none, report) = super::ready(&mods, "fr", &[]);
    assert!(none.is_none());
    assert!(report.error.unwrap().contains("the pack is for de"));
}

// ---------------------------------------------------------------- achievements

// ---------------------------------------------------------------- the packs that ship
