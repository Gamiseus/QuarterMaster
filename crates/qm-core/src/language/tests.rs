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

/// One file a pack may not hold refuses the pack; it is never skipped over.
#[test]
fn any_other_file_refuses_the_pack() {
    for extra in [
        "main.lua",
        "game.lua",
        "mod.json",
        "qm.toml",
        "faction.toml",
        "winmm.dll",
        "luasteam.dll",
        "pack.zip",
        "readme.md",
        "fonts/font.lua",
        "fonts/a.lua.ttf",
        "fonts/deep/a.ttf",
        "mods/x.lua",
        "mods/deep/x.json",
        "mods/x.json.exe",
        "mods/.json",
        "assets/sprites/allied_idle.png",
        "includes/ai.lua",
        "launcher.json.lua",
        "Language.json.bak",
        "language",
    ] {
        let err = load(&[("language.json", META.as_bytes()), (extra, b"{}")]).unwrap_err();
        assert!(err.contains("holds only texts and fonts"), "{extra}: {err}");
    }
    // An empty folder of another name is no pack either.
    let dir = pack(&[("language.json", META.as_bytes())]);
    fs::create_dir(dir.path().join("includes")).unwrap();
    assert!(Pack::load(dir.path()).is_err());
}

#[test]
fn pack_paths_cannot_leave_the_pack() {
    for path in [
        "../game.json",
        "mods/../../x.json",
        "mods/..\\x.json",
        "/game.json",
        "C:/x.json",
        "mods/a b.json",
        "mods/con\u{0}.json",
        "fonts/ünicode.ttf",
    ] {
        assert_eq!(pack_file(path), None, "{path}");
    }
}

#[cfg(windows)]
#[test]
fn a_link_refuses_the_pack() {
    let elsewhere = pack(&[("x.json", b"{}")]);
    let dir = pack(&[("language.json", META.as_bytes())]);
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(dir.path().join("mods"))
        .arg(elsewhere.path())
        .output()
        .unwrap();
    assert!(made.status.success());
    let err = Pack::load(dir.path()).unwrap_err();
    assert!(err.contains("can't hold a link"), "{err}");
}

#[test]
fn a_pack_says_what_it_is() {
    for (meta, why) in [
        ("{}", "language.json"),
        (
            r#"{"format":2,"code":"de","name":"Deutsch","version":"1"}"#,
            "format 2",
        ),
        (
            r#"{"format":1,"code":"en","name":"English","version":"1"}"#,
            "not a language code",
        ),
        (
            r#"{"format":1,"code":"../x","name":"X","version":"1"}"#,
            "not a language code",
        ),
        (
            r#"{"format":1,"code":"de","name":" ","version":"1"}"#,
            "a name and a version",
        ),
        (
            r#"{"format":1,"code":"de","name":"Deutsch","version":"1","achievements":true}"#,
            "unknown field",
        ),
        (
            r#"{"format":1,"code":"de","name":"Deutsch","version":"1","script":"x.lua"}"#,
            "unknown field",
        ),
    ] {
        let err = load(&[("language.json", meta.as_bytes())]).unwrap_err();
        assert!(err.contains(why), "{meta}: {err}");
    }
    assert!(load(&[("game.json", b"{}")])
        .unwrap_err()
        .contains("no language.json"));
}

#[test]
fn texts_are_texts() {
    for bad in [
        &br#"["a"]"#[..],
        br#"{"A text":1}"#,
        br#"{"A text":["x"]}"#,
        br#"{"A text":{"text":"x","in":{},"lua":"os.exit()"}}"#,
        br#"{"A text":"x","A text":"y"}"#,
        br#"{"A text":"x""#,
        b"\xff\xfe",
    ] {
        assert!(
            load(&[("language.json", META.as_bytes()), ("game.json", bad)]).is_err(),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
    assert!(load(&[
        ("language.json", META.as_bytes()),
        ("launcher.json", br#"{"k":{"lots":"x"}}"#)
    ])
    .is_err());
}

#[test]
fn fonts_are_fonts() {
    let good = font();
    let mut cut = good.clone();
    cut.truncate(30);
    let mut far = good.clone();
    far[20..24].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    for (bytes, why) in [
        (&b"MZ\x90\0"[..], "not a TrueType"),
        (b"", "not a TrueType"),
        (&cut, "damaged"),
        (&far, "damaged"),
    ] {
        let err = load(&[
            ("language.json", META.as_bytes()),
            ("fonts/a.ttf", bytes),
            ("fonts/a.txt", b"l"),
        ])
        .unwrap_err();
        assert!(err.contains(why), "{err}");
    }
    let err = load(&[("language.json", META.as_bytes()), ("fonts/a.ttf", &good)]).unwrap_err();
    assert!(err.contains("licence"), "{err}");
}

#[test]
fn entries_that_cannot_work_are_left_out_and_named() {
    let long = "x".repeat(9_000);
    let cases = [
        (entry("{1#} men", "Mann"), "same values"),
        (entry("{1#} men", "{1} {2} Mann"), "same values"),
        (entry("men", "{1} Mann"), "same values"),
        (entry("{2} by {1}", "{1} {2}"), "in order"),
        (entry("Hit {1}{2}", "{1}{2}"), "side by side"),
        (entry("{1} XP", "{1} EP"), "too little text"),
        (entry("{1}", "{1}"), "no letters"),
        (entry("100%", "100 %"), "no letters"),
        (entry("OK", "a\u{1b}[31m"), "can't be shown"),
        (entry("OK", "a\0b"), "can't be shown"),
        (entry("OK", "a\u{202e}b"), "can't be shown"),
        (entry("OK", &long), "far longer"),
    ];
    for (e, why) in cases {
        let err = check_entry(&e).unwrap_err();
        assert!(err.contains(why), "{:?}: {err}", e.en);
    }
    for fine in [
        entry("{1#}s", "{1} Sek."),
        entry("{1}|{2#} hp", "{1}|{2} LP"),
        entry("{1} picked up by {2}", "{2} hebt {1} auf"),
        entry("a {curly} text", "ein {curly} Text"),
        entry("100% health", "100 % %s %d Leben"),
    ] {
        assert_eq!(check_entry(&fine), Ok(()), "{}", fine.en);
    }
    let mut left_out = Vec::new();
    let got = read_entries(
        r#"{"{1#} men":"Mann","OK":"Gut"," OK ":"Noch einmal"}"#,
        "game.json",
        &mut left_out,
    )
    .unwrap();
    assert_eq!(got, vec![entry("OK", "Gut")]);
    assert_eq!(left_out.len(), 2, "{left_out:?}");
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
fn whole_texts_only() {
    run(
        &[
            ("mine", "Mine"),
            ("a bounding mine", "eine Springmine"),
            ("{1#} mi", "{1} Meilen"),
            ("OPTIONS", "OPTIONEN"),
        ],
        r#"
eq(show("OPTIONS"), "OPTIONEN")
eq(show("a bounding mine"), "eine Springmine")
eq(show("3.5 mi"), "3.5 Meilen")
-- Nothing inside a longer text is touched.
eq(show("an anti-tank mine"), "an anti-tank mine")
eq(show("3 mines"), "3 mines")
eq(show("OPTIONS MENU"), "OPTIONS MENU")
eq(show("  OPTIONS  "), "  OPTIONEN  ")
eq(show(""), "") eq(show("12:30"), "12:30") eq(show("???"), "???")
"#,
    );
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

/// The game puts some texts in capitals, or on one line, before it draws them.
#[test]
fn capitals_and_line_breaks_the_game_changed() {
    run(
        &[
            ("Bronze Star", "Bronzestern für Übermut"),
            ("{1} earned", "{1} verdient"),
            (
                "Kill 100 men,\n  no losses",
                "Töte 100 Mann,\nkeine Verluste",
            ),
            ("mine detector", "ein Minensucher"),
        ],
        r#"
eq(show("BRONZE STAR"), "BRONZESTERN FÜR ÜBERMUT")
eq(show("BRONZE STAR EARNED"), "BRONZESTERN FÜR ÜBERMUT VERDIENT")
eq(show("Kill 100 men,\n  no losses"), "Töte 100 Mann,\nkeine Verluste")
eq(show("Kill 100 men, no losses"), "Töte 100 Mann, keine Verluste")
eq(show("Mine detector"), "Ein Minensucher")
"#,
    );
}

#[test]
fn lines_and_sentences() {
    run(
        &[
            ("He was brave.", "Er war tapfer."),
            ("{1} saw it.", "{1} sah es."),
            ("We miss him!", "Er fehlt uns!"),
            ("Damage List:", "Schäden:"),
            ("- Engine hit", "- Motortreffer"),
        ],
        r#"
eq(show("He was brave. We miss him!"), "Er war tapfer. Er fehlt uns!")
-- "Pvt. Smith" is no end of a sentence.
eq(show("He was brave. Pvt. Smith saw it. We miss him!"), "Er war tapfer. Pvt. Smith sah es. Er fehlt uns!")
-- All or nothing, never half of each.
eq(show("He was brave. Nobody knew. We miss him!"), "He was brave. Nobody knew. We miss him!")
eq(show("Old Betsy,\nDamage List:\n- Engine hit"), "Old Betsy,\nSchäden:\n- Motortreffer")
"#,
    );
}

/// A template with much room for values stays inside its own sentence.
#[test]
fn a_template_does_not_reach_over_sentences() {
    run(
        &[
            ("He was at {1} during {2}.", "Er war bei {1} während {2}."),
            ("He saved the life of {1}.", "Er rettete {1} das Leben."),
            ("{1} is with us today.", "{1} ist heute bei uns."),
            ("It rained.", "Es regnete."),
            ("Rally!! Move {1#}% faster.", "Sammeln!! {1}% schneller."),
            ("{1} joins the squad", "{1} kommt dazu"),
            ("It rained. It snowed.", "Regen und Schnee."),
            ("{1} was behind the {2}.", "{1} stand hinter dem {2}."),
        ],
        r#"
eq(show("It rained. He was at the mill during the raid. It rained."), "Es regnete. Er war bei the mill während the raid. Es regnete.")
eq(show("He saved the life of D. Kaufman. Kaufman is with us today."), "Er rettete D. Kaufman das Leben. Kaufman ist heute bei uns.")
-- One sentence without a translation: all of it stays, and no template takes in the rest.
local odd = "He was at the mill during the raid. Nobody knew. It rained."
eq(show(odd), odd)
eq(show("Rally!! Move 20% faster."), "Sammeln!! 20% schneller.")
-- A gun's name can end in one letter; a name after a full stop can start small.
eq(show("Pvt. D. Kaufman was behind the Vickers K. It rained."), "Pvt. D. Kaufman stand hinter dem Vickers K. Es regnete.")
eq(show("It rained. the new 2lt joins the squad"), "Es regnete. the new 2lt kommt dazu")
-- An entry for two sentences counts before one for the first alone.
eq(show("He saved the life of D. Kaufman. It rained. It snowed."), "Er rettete D. Kaufman das Leben. Regen und Schnee.")
eq(show("Sgt. J. Green joins the squad"), "Sgt. J. Green kommt dazu")
"#,
    );
}

#[test]
fn coloured_text_and_other_values() {
    run(
        &[("SQUAD", "TRUPP")],
        r#"
local red, t = { 1, 0, 0 }, nil
t = show({ red, "SQUAD", red, 5 })
eq(t[1], red) eq(t[2], "TRUPP") eq(t[4], 5)
local same = { red, "A. Name" }
eq(show(same), same)                 -- nothing to translate: the game's own table
local own = { red, "SQUAD" } show(own) eq(own[2], "SQUAD") -- and never changed in place
eq(show(12), 12)
g.printf("SQUAD", 0, 0, 100) eq(last(), "TRUPP")
g.printf("SQUAD", g.getFont(), 0, 0, 100) eq(last(), "TRUPP")
g.newText(g.getFont(), "SQUAD") eq(last(), "TRUPP")
eq(g.getFont():getWidth("SQUAD"), 50)
eq(select(2, g.getFont():getWrap("SQUAD", 100))[1], "TRUPP")
"#,
    );
}

/// A word the game uses for two things has another translation in the file that says it.
#[test]
fn a_word_can_differ_by_file() {
    let fire = Entry {
        en: "FIRE".into(),
        text: "FEUER".into(),
        places: BTreeMap::from([("careerMenu".to_string(), "FEUERKRAFT".to_string())]),
    };
    let only_there = Entry {
        en: "CLEAR".into(),
        text: String::new(),
        places: BTreeMap::from([("careerMenu".to_string(), "HEITER".to_string())]),
    };
    assert_eq!(check_entry(&fire), Ok(()));
    run_as(
        "de",
        false,
        &[fire, only_there],
        r#"
career = assert(loadstring("return function(t) g.print(t) end", "@includes/careerMenu.lua"))()
battle = assert(loadstring("return function(t) g.print(t) end", "@includes/drawFiles.lua"))()
career("FIRE") eq(last(), "FEUERKRAFT") battle("FIRE") eq(last(), "FEUER") career(" FIRE ") eq(last(), " FEUERKRAFT ")
career("CLEAR") eq(last(), "HEITER") battle("CLEAR") eq(last(), "CLEAR")
"#,
    );
}

/// What a pack holds is data to the last byte: Lua in it, patterns, format marks, closing quotes.
#[test]
fn nothing_in_a_pack_runs() {
    let nasty = [
        ("One text", "\" .. os.exit(1) .. \""),
        ("Two texts", "]] os.exit(1) --[["),
        ("Three", "\\\" \\n \\0 %1 %d %s %% ${x}"),
        ("Four of", "5:abc3:T"),
        ("%d+ (.*) [x]", "a pattern"),
        ("Six {1}", "%1 {1} %0"),
        ("]] error() --[[", "seven"),
    ];
    run(
        &nasty,
        r#"
os.exit = function() error("ran") end
eq(show("One text"), "\" .. os.exit(1) .. \"")
eq(show("Two texts"), "]] os.exit(1) --[[")
eq(show("Three"), "\\\" \\n \\0 %1 %d %s %% ${x}")
eq(show("Four of"), "5:abc3:T")
eq(show("12 any [x]"), "12 any [x]")
eq(show("%d+ (.*) [x]"), "a pattern")
eq(show("Six %1"), "%1 %1 %0")
eq(show("]] error() --[["), "seven")
"#,
    );
}

/// Without mods the game's state has nothing new in it; with mods there is QM.Language.
#[test]
fn the_runtime_leaves_no_global_without_mods() {
    let e = [entry("SQUAD", "TRUPP")];
    run_as("de", false, &e, r#"eq(#new, 0) eq(rawget(_G, "QM"), nil)"#);
    run_as(
        "de",
        true,
        &e,
        r#"eq(QM.Language.code, "de") eq(QM.Language.translate("SQUAD"), "TRUPP")"#,
    );
}

#[test]
fn fonts_get_the_letters_they_lack() {
    run(
        &[("SQUAD", "TRUPP")],
        r#"
local f = g.newFont("fonts/impact.ttf", 20)
eq(f.from, "fonts/impact.ttf") eq(f.size, 20) eq(#f.extra, 1) eq(f.extra[1].size, 20) eq(f.extra[1].from.bytes, "font bytes")
eq(g.newFont(14).extra[1].size, 14)
eq(g.getFont().extra[1].size, 12) -- the one LOVE starts with
eq(g.newFont("fonts/impact.ttf", 20).extra[1], f.extra[1]) -- made once a size
"#,
    );
}

/// With Sharp picture the game's fonts have more pixels to a letter, and the pack's need as many.
#[test]
fn the_packs_letters_have_as_many_pixels_as_the_fonts() {
    run(
        &[("SQUAD", "TRUPP")],
        r#"
getmetatable(g.getFont()).__index.getDPIScale = function(self) return self.dpi or 1 end
local sharp = g.newFont("fonts/impact.ttf", 20, "normal", 1.5)
eq(sharp.dpi, 1.5) eq(sharp.extra[1].dpi, 1.5) eq(sharp.extra[1].size, 20)
eq(g.newFont("fonts/impact.ttf", 20).extra[1].dpi, 1) -- not the ones of the sharp font
"#,
    );
}

/// Chinese has no spaces to break lines at.
#[test]
fn chinese_lines_break_between_characters() {
    let e = [entry(
        "Long",
        "战壕战争，构筑你的牌组。对阵 German 指挥官（奥托）。",
    )];
    run_as(
        "zh-Hans",
        false,
        &e,
        r#"
g.printf("Long", 0, 0, 60)
for line in (last() .. "\n"):gmatch("(.-)\n") do
  assert(g.getFont():getWidth(line) <= 80, line)
  for _, c in ipairs({ "，", "。", "）" }) do assert(line:sub(1, 3) ~= c, "starts with " .. c) end
  assert(line:sub(-3) ~= "（", "ends with an opening bracket")
  assert(not line:find("^%s") and not line:find("%s$"), "[" .. line .. "]")
end
eq((last():gsub("[\n ]", "")), (("战壕战争，构筑你的牌组。对阵 German 指挥官（奥托）。"):gsub(" ", "")))
assert(last():find("German", 1, true), "a word stays whole")
g.printf("Long", 0, 0, 1000) assert(not last():find("\n"), "a line that fits stays")
"#,
    );
}

/// A pack made to be slow: many values and repeated text. One lookup stays short.
#[test]
fn a_slow_template_gives_up() {
    let en: String = (1..=12).map(|i| format!("{{{i}}}a ")).collect::<String>() + "zzz";
    let to: String = (1..=12).map(|i| format!("{{{i}}}")).collect();
    let e = entry(en.trim(), &to);
    assert_eq!(check_entry(&e), Ok(()));
    run_as(
        "de",
        false,
        &[e],
        r#"local t = os.clock() for i = 1, 20 do show(("a "):rep(90) .. i) end assert(os.clock() - t < 2, "too slow")"#,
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
            ("mod.json", r#"{"id": "modc", "name": "C", "version": "1.0.0"}"#),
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

fn staged() -> (tempfile::TempDir, PathBuf, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    let mods = dir.path().join("Mods");
    let save = dir.path().join("mnb");
    write(&mods, &[("qm/launch-config.json", b"{}")]);
    write(
        &save,
        &[
            ("saveMNB3.lua", b""),
            ("saveModSettings.lua", b""),
            ("backUp.lua", b""),
            ("shot.png", b""),
            ("coop/x.lua", b""),
        ],
    );
    // What the older Chinese patch's uninstaller leaves behind.
    fs::create_dir_all(save.join("includes")).unwrap();
    (dir, mods, vec![save])
}

#[test]
fn a_language_alone_keeps_achievements() {
    let (_dir, mods, saves) = staged();
    assert_eq!(
        achievement_blockers(&mods, &saves, false),
        Vec::<String>::new()
    );
    assert_eq!(
        achievement_blockers(&mods, &[saves[0].join("none")], false),
        Vec::<String>::new()
    );
}

#[test]
fn anything_else_turns_achievements_off() {
    let (_dir, mods, saves) = staged();
    assert_eq!(
        achievement_blockers(&mods, &saves, true).len(),
        1,
        "developer commands"
    );
    // Whatever the folder calls itself.
    for name in [
        "ExampleMod/mod.json",
        "language/language.json",
        "zh-Hans/language.json",
        "loose.txt",
    ] {
        let (_dir, mods, saves) = staged();
        write(&mods, &[(name, b"{}")]);
        let why = achievement_blockers(&mods, &saves, false);
        assert_eq!(why.len(), 1, "{name}: {why:?}");
    }
    for name in [
        "main.lua",
        "conf.lua",
        "luasteam.lua",
        "luasteam.dll",
        "Includes/localisation.lua",
        "includes/deep/x.lua",
        "sprites/allied_idle.png",
        "fonts/cn.ttf",
        "moonshine/init.lua",
    ] {
        let (_dir, mods, saves) = staged();
        write(&saves[0], &[(name, b"x")]);
        let why = achievement_blockers(&mods, &saves, false);
        assert_eq!(why.len(), 1, "{name}: {why:?}");
    }
    assert_eq!(
        achievement_blockers(&mods.join("gone"), &saves, false).len(),
        1
    );
}

// ---------------------------------------------------------------- the packs that ship

/// The packs in `languages/` load, with nothing left out.
#[test]
fn the_shipped_packs_are_whole() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../languages");
    let mut count = 0;
    let is_pack = |e: &fs::DirEntry| e.path().is_dir() && e.file_name() != "example";
    for e in fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(is_pack)
    {
        let code = e.file_name().to_string_lossy().into_owned();
        let p = Pack::load(&e.path()).unwrap_or_else(|why| panic!("{code}: {why}"));
        assert_eq!(p.meta.code, code, "the folder is named after the code");
        assert_eq!(p.left_out, Vec::<String>::new(), "{code}");
        count += 1;
    }
    assert!(count > 0);
}
