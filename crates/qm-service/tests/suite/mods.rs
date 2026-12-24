#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::PROBE_TOML;
use qm_schema::{ConfigValue, ModSettingsStore};
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Loadable, ModSummary, Scope, Service};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Ctx {
    fx: support::Fixture,
    probe: Arc<FakeProbe>,
    svc: Service,
}

fn ctx() -> Ctx {
    let fx = support::Fixture::new();
    fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    Ctx { fx, probe, svc }
}

fn warm(svc: &Service) {
    svc.warm_mods();
    assert!(svc.jobs().wait_idle(Duration::from_secs(20)));
}

fn ready_mods(svc: &Service) -> Vec<ModSummary> {
    match svc.mods_list() {
        Loadable::Ready(v) => v,
        Loadable::Loading => panic!("mods still loading"),
    }
}

fn stop_game(c: &Ctx) {
    c.probe.exit(4242);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn mods_list_loading_then_ready_after_warm() {
    let c = ctx();
    assert!(matches!(c.svc.mods_list(), Loadable::Loading));
    warm(&c.svc);
    let mods = ready_mods(&c.svc);
    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].id, "probe");
    assert_eq!(mods[0].version, "1.0.0");
}

#[test]
fn set_enabled_updates_active_profile() {
    let c = ctx();
    warm(&c.svc);
    let off = c.svc.mod_set_enabled("probe", false).unwrap();
    assert!(!off.enabled);
    assert!(!c
        .svc
        .profile_get("default")
        .unwrap()
        .enabled_mods
        .contains(&"probe".into()));

    let on = c.svc.mod_set_enabled("probe", true).unwrap();
    assert!(on.enabled);
    let prof = c.svc.profile_get("default").unwrap();
    assert_eq!(
        prof.enabled_mods.iter().filter(|m| *m == "probe").count(),
        1
    );
    assert!(ready_mods(&c.svc)[0].enabled);
    // Activation staged the mod into the profile's Mods folder.
    assert!(c
        .fx
        .paths
        .profiles_dir
        .join("default")
        .join("Mods")
        .join("probe")
        .exists());
    assert_eq!(
        c.svc.mod_set_enabled("missing", true).unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn two_edits_at_once_both_reach_the_saved_profile() {
    let c = ctx();
    c.fx.add_mod(
        "other",
        "1.0.0",
        "[mod]\nid = \"other\"\nname = \"other\"\nversion = \"1.0.0\"\n",
    );
    warm(&c.svc);
    let ids = ["probe", "other"];
    // Rounds, as one overlap of read and save is enough to lose an edit without the lock.
    for _ in 0..10 {
        for id in ids {
            c.svc.mod_set_enabled(id, false).unwrap();
        }
        let go = Arc::new(std::sync::Barrier::new(ids.len()));
        let threads: Vec<_> = ids
            .into_iter()
            .map(|id| {
                let (svc, go) = (c.svc.clone(), go.clone());
                std::thread::spawn(move || {
                    go.wait();
                    svc.mod_set_enabled(id, true).unwrap();
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let saved = c.fx.paths.get_profile("default").unwrap().enabled_mods;
        assert!(
            ids.iter().all(|id| saved.iter().any(|m| m == id)),
            "{saved:?}"
        );
    }
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(20)));
}

#[test]
fn mod_set_enabled_refused_while_running() {
    let c = ctx();
    warm(&c.svc);
    c.probe.set_running(Some(4242));
    assert_eq!(
        c.svc.mod_set_enabled("probe", true).unwrap_err().kind,
        ErrorKind::GameRunning
    );
    assert_eq!(
        c.svc.mod_uninstall("probe").unwrap_err().kind,
        ErrorKind::GameRunning
    );
    stop_game(&c);
}

#[test]
fn config_set_writes_profile_settings_file() {
    let c = ctx();
    warm(&c.svc);
    let mut vals = HashMap::new();
    vals.insert("speed".to_string(), ConfigValue::Number(2.0));
    vals.insert("loud".to_string(), ConfigValue::Bool(true));
    let out = c.svc.mod_config_set("probe", vals).unwrap();
    assert_eq!(out.get("speed"), Some(&ConfigValue::Number(2.0)));

    let prof_file =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("saveModSettings.lua");
    let store = ModSettingsStore::from_path(&prof_file).unwrap();
    assert_eq!(
        store.mods["probe"].get("loud"),
        Some(&ConfigValue::Bool(true))
    );
    let mirror = ModSettingsStore::from_path(&c.fx.save_dir.join("saveModSettings.lua")).unwrap();
    assert_eq!(mirror, store);

    // Merges with existing values.
    let mut more = HashMap::new();
    more.insert("speed".to_string(), ConfigValue::Number(3.0));
    let out = c.svc.mod_config_set("probe", more).unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(
        c.svc.mod_detail("probe").unwrap().saved_config.get("speed"),
        Some(&ConfigValue::Number(3.0))
    );

    let reset = c
        .svc
        .mod_config_reset("probe", qm_service::ConfigResetMode::Defaults)
        .unwrap();
    assert!(reset.is_empty());
}

#[test]
fn uninstall_removes_library_and_profile_refs() {
    let c = ctx();
    warm(&c.svc);
    c.svc.mod_set_enabled("probe", true).unwrap();
    let mut other = c.fx.paths.get_profile("vanilla").unwrap();
    other.enabled_mods.push("probe".into());
    other.mod_priorities.insert("probe".into(), 10);
    other.locked_mods.push("probe".into());
    other.favorites.push("probe".into());
    other.mod_notes.insert("probe".into(), "note".into());
    other.pinned_versions.insert("probe".into(), "1.0.0".into());
    c.fx.paths.save_profile(&other).unwrap();

    c.svc.mod_uninstall("probe").unwrap();
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(20)));

    assert!(!c.fx.paths.library_dir.join("probe").exists());
    for p in c.fx.paths.list_profiles() {
        assert!(!p.enabled_mods.contains(&"probe".into()), "{}", p.id);
        assert!(!p.mod_priorities.contains_key("probe"));
        assert!(!p.locked_mods.contains(&"probe".into()));
        assert!(!p.favorites.contains(&"probe".into()));
        assert!(!p.mod_notes.contains_key("probe"));
        assert!(!p.pinned_versions.contains_key("probe"));
    }
    assert!(ready_mods(&c.svc).is_empty());
    assert!(!c
        .fx
        .paths
        .profiles_dir
        .join("default")
        .join("Mods")
        .join("probe")
        .exists());
    assert_eq!(
        c.svc.mod_uninstall("probe").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn mod_detail_is_cached_until_mods_invalidated() {
    let c = ctx();
    let readme =
        c.fx.paths
            .library_dir
            .join("probe")
            .join("1.0.0")
            .join("README.md");
    std::fs::write(&readme, "# Probe").unwrap();
    warm(&c.svc);

    let first = c.svc.mod_detail("probe").unwrap();
    assert_eq!(first.readme_md.as_deref(), Some("# Probe"));
    assert!(first.integrity.untracked.contains(&"README.md".to_string()));

    std::fs::remove_file(&readme).unwrap();
    let second = c.svc.mod_detail("probe").unwrap();
    assert_eq!(second.readme_md.as_deref(), Some("# Probe"));
    // The integrity check was not re-run.
    assert_eq!(second.integrity, first.integrity);

    c.svc.invalidate(Scope::Mods);
    warm(&c.svc);
    let third = c.svc.mod_detail("probe").unwrap();
    assert_eq!(third.readme_md, None);
    assert!(!third.integrity.untracked.contains(&"README.md".to_string()));
}

#[test]
fn invalidate_mods_refills_mods_list() {
    let c = ctx();
    warm(&c.svc);
    c.fx.add_mod("second", "1.0.0", PROBE_TOML);
    c.svc.invalidate(Scope::Mods);
    let deadline = Instant::now() + Duration::from_secs(20);
    let ids = loop {
        if let Loadable::Ready(v) = c.svc.mods_list() {
            break v.into_iter().map(|m| m.id).collect::<Vec<_>>();
        }
        assert!(Instant::now() < deadline, "mods_list stayed Loading");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(ids.contains(&"second".to_string()), "{ids:?}");
}

#[test]
fn corrupt_settings_file_is_not_overwritten() {
    let c = ctx();
    warm(&c.svc);
    let file =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("saveModSettings.lua");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "return {{{ not lua").unwrap();
    let mut vals = HashMap::new();
    vals.insert("speed".to_string(), ConfigValue::Number(2.0));
    let e = c.svc.mod_config_set("probe", vals).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Io);
    assert_eq!(
        e.message,
        "Mod settings file could not be read; it was not changed."
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "return {{{ not lua"
    );
}

#[test]
fn asset_only_folder_listed_with_files() {
    let c = ctx();
    let src = c.fx.tmp.path().join("src_mods").join("SoundSwap");
    std::fs::create_dir_all(src.join("assets/sounds")).unwrap();
    std::fs::write(src.join("assets/sounds/garand1.wav"), b"RIFF").unwrap();
    std::fs::write(src.join("assets/sounds/new_shot.wav"), b"RIFF").unwrap();
    std::fs::write(src.join("assets/notes.md"), b"not an asset").unwrap();
    c.fx.paths.import_mod_from_path(&src, None, false).unwrap();
    warm(&c.svc);

    let mods = ready_mods(&c.svc);
    let m = mods
        .iter()
        .find(|m| m.name == "SoundSwap")
        .expect("listed under its folder name");
    assert_eq!(m.kind, qm_manager::ModKind::Assets);
    assert_eq!(
        mods.iter().find(|m| m.id == "probe").unwrap().kind,
        qm_manager::ModKind::Managed
    );

    // Before the game files are read, overrides are unknown.
    let d = c.svc.mod_detail(&m.id).unwrap();
    let paths: Vec<_> = d.asset_files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        ["assets/sounds/garand1.wav", "assets/sounds/new_shot.wav"]
    );
    assert!(d.asset_files.iter().all(|f| f.overrides_vanilla.is_none()));

    let lua = "garandSound = love.audio.newSource(\"sounds/garand1.wav\", \"static\")\n";
    qm_service::testing::seed_vanilla(
        &c.svc,
        qm_service::VanillaFiles {
            game_version: "t".into(),
            info: None,
            files: HashMap::from([("main.lua".to_string(), lua.to_string())]),
            assets: Some(Arc::new(
                qm_core::patch::loader::VanillaAssetIndex::from_lua_sources([lua]),
            )),
            listing: None,
        },
    );
    let d = c.svc.mod_detail(&m.id).unwrap();
    let marks: Vec<_> = d.asset_files.iter().map(|f| f.overrides_vanilla).collect();
    assert_eq!(marks, [Some(true), Some(false)]);
}

/// The game archive lists files the Lua sources never name (paths built in a loop), so the
/// override mark comes from the archive listing.
#[test]
fn asset_overrides_come_from_the_game_archive() {
    let c = ctx();
    c.fx.set_game_files(&[
        (
            "main.lua",
            "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\n",
        ),
        ("sounds/vo/axis/axisHurt7.wav", "RIFF"),
    ]);
    let src = c.fx.tmp.path().join("src_mods").join("VoicePack");
    std::fs::create_dir_all(src.join("assets/sounds/vo/axis")).unwrap();
    std::fs::write(src.join("assets/sounds/vo/axis/axisHurt7.wav"), b"RIFF").unwrap();
    std::fs::write(src.join("assets/sounds/vo/axis/axisHurt99.wav"), b"RIFF").unwrap();
    c.fx.paths.import_mod_from_path(&src, None, false).unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(30)));

    let mods = ready_mods(&c.svc);
    let m = mods.iter().find(|m| m.name == "VoicePack").unwrap();
    let d = c.svc.mod_detail(&m.id).unwrap();
    let marks: Vec<_> = d
        .asset_files
        .iter()
        .map(|f| (f.path.as_str(), f.overrides_vanilla))
        .collect();
    assert_eq!(
        marks,
        [
            ("assets/sounds/vo/axis/axisHurt7.wav", Some(true)),
            ("assets/sounds/vo/axis/axisHurt99.wav", Some(false)),
        ]
    );
}

/// What the game's Mod Settings menu does: writes the save folder's copy only, later than
/// the launcher's last write.
fn game_writes_settings(c: &Ctx, value: f64, later_by: u64) {
    let live = c.fx.save_dir.join("saveModSettings.lua");
    let mut store = ModSettingsStore::from_path(&live).unwrap();
    store
        .mods
        .entry("probe".into())
        .or_default()
        .insert("range".into(), ConfigValue::Number(value));
    store.save_to_path(&live).unwrap();
    let f = std::fs::File::options().write(true).open(&live).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(later_by))
        .unwrap();
}

fn range_in(path: &std::path::Path) -> Option<ConfigValue> {
    ModSettingsStore::from_path(path)
        .unwrap()
        .mods
        .get("probe")?
        .get("range")
        .cloned()
}

#[test]
fn options_changed_in_the_game_are_kept_by_the_launcher_and_the_next_launch() {
    let c = ctx();
    let profile_copy =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("saveModSettings.lua");
    let live = c.fx.save_dir.join("saveModSettings.lua");
    let mut vals = HashMap::new();
    vals.insert("range".to_string(), ConfigValue::Number(400.0));
    c.svc.mod_config_set("probe", vals).unwrap();
    assert_eq!(range_in(&profile_copy), Some(ConfigValue::Number(400.0)));

    // Changed in the game: the Options tab shows it, and a launcher edit keeps it.
    game_writes_settings(&c, 650.0, 10);
    let mut more = HashMap::new();
    more.insert("volume".to_string(), ConfigValue::Number(3.0));
    let out = c.svc.mod_config_set("probe", more).unwrap();
    assert_eq!(out.get("range"), Some(&ConfigValue::Number(650.0)));
    assert_eq!(range_in(&profile_copy), Some(ConfigValue::Number(650.0)));
    assert_eq!(range_in(&live), Some(ConfigValue::Number(650.0)));

    // Changed in the game again: the next launch (activation) keeps it.
    game_writes_settings(&c, 800.0, 20);
    c.fx.paths.activate_profile("default").unwrap();
    assert_eq!(range_in(&live), Some(ConfigValue::Number(800.0)));
    assert_eq!(range_in(&profile_copy), Some(ConfigValue::Number(800.0)));
}

#[test]
fn a_save_folder_file_that_does_not_read_is_never_copied_into_the_profile() {
    let c = ctx();
    let mut vals = HashMap::new();
    vals.insert("range".to_string(), ConfigValue::Number(400.0));
    c.svc.mod_config_set("probe", vals).unwrap();
    let live = c.fx.save_dir.join("saveModSettings.lua");
    std::fs::write(&live, "return {{{").unwrap();
    let f = std::fs::File::options().write(true).open(&live).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(10))
        .unwrap();
    assert!(!c.fx.paths.capture_live_mod_settings("default"));
    let profile_copy =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("saveModSettings.lua");
    assert_eq!(range_in(&profile_copy), Some(ConfigValue::Number(400.0)));
}

// ---- only what the player changed is stored ----

/// Installs `opts` `version`, whose switch `ahead` and number `range` start at these values.
fn install_opts(c: &Ctx, version: &str, ahead: bool, range: u32, policy: Option<&str>) {
    let dir = c.fx.tmp.path().join(format!("opts-{version}"));
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = serde_json::json!({ "id": "opts", "name": "Opts", "version": version });
    std::fs::write(dir.join("mod.json"), manifest.to_string()).unwrap();
    std::fs::write(
        dir.join("qm.toml"),
        format!("[manifest]\nversion = \"{version}\"\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join("config.toml"),
        format!(
            "[[options]]\nid = \"ahead\"\nlabel = \"Ahead\"\ntype = \"checkbox\"\ndefault = {ahead}\n\n\
             [[options]]\nid = \"range\"\nlabel = \"Range\"\ntype = \"slider\"\nmin = 0\nmax = 900\ndefault = {range}\n"
        ),
    )
    .unwrap();
    c.fx.paths
        .import_mod_from_path_with_options(&dir, None, false, None, policy.map(String::from))
        .unwrap();
    warm(&c.svc);
}

fn settings_of(c: &Ctx, profile: &str) -> std::path::PathBuf {
    c.fx.paths
        .profiles_dir
        .join(profile)
        .join("saveModSettings.lua")
}

fn stored(path: &std::path::Path) -> Vec<(String, ConfigValue)> {
    let mut store = ModSettingsStore::from_path(path).unwrap();
    let mut out: Vec<_> = store
        .mods
        .remove("opts")
        .unwrap_or_default()
        .into_iter()
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// A settings file as QuarterMaster wrote it before 3.3.0: every option, changed or not.
fn write_all(path: &std::path::Path, ahead: bool, range: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!("local _={{}}\n_[1]={{ahead={ahead},range={range}}}\nreturn {{opts=_[1]}}"),
    )
    .unwrap();
}

#[test]
fn an_option_set_back_to_its_default_is_no_longer_stored() {
    let c = ctx();
    install_opts(&c, "1.0.0", false, 400, None);
    let set = |k: &str, v: ConfigValue| {
        c.svc
            .mod_config_set("opts", HashMap::from([(k.to_string(), v)]))
            .unwrap()
    };
    assert_eq!(set("ahead", ConfigValue::Bool(true)).len(), 1);
    assert_eq!(set("range", ConfigValue::Number(650.0)).len(), 2);
    let left = set("ahead", ConfigValue::Bool(false));
    assert_eq!(left.keys().collect::<Vec<_>>(), ["range"]);
    let only_range = vec![("range".to_string(), ConfigValue::Number(650.0))];
    assert_eq!(stored(&settings_of(&c, "default")), only_range);
    assert_eq!(
        stored(&c.fx.save_dir.join("saveModSettings.lua")),
        only_range
    );
    let left = c
        .svc
        .mod_config_reset("opts", qm_service::ConfigResetMode::Defaults)
        .unwrap();
    assert!(left.is_empty());
    assert!(stored(&settings_of(&c, "default")).is_empty());
}

#[test]
fn an_update_brings_its_new_default_to_options_left_alone() {
    let c = ctx();
    install_opts(&c, "1.0.0", false, 400, None);
    // The active profile changed the range; the other one nothing. Neither has run the game since.
    let mut other = c.fx.paths.get_profile("default").unwrap();
    other.id = "other".into();
    other.name = "Other".into();
    c.fx.paths.save_profile(&other).unwrap();
    write_all(&settings_of(&c, "default"), false, 650);
    write_all(&settings_of(&c, "other"), false, 400);

    install_opts(&c, "1.1.0", true, 500, None);
    let only_range = vec![("range".to_string(), ConfigValue::Number(650.0))];
    assert_eq!(stored(&settings_of(&c, "default")), only_range);
    assert_eq!(
        stored(&c.fx.save_dir.join("saveModSettings.lua")),
        only_range
    );
    assert!(stored(&settings_of(&c, "other")).is_empty());

    // They differ in the range alone: 650 against the new default.
    let diff = c.fx.paths.diff_profiles("default", "other").unwrap();
    let range = ("opts", "range", "650", "500");
    let range = (
        range.0.into(),
        range.1.into(),
        range.2.into(),
        range.3.into(),
    );
    assert_eq!(diff.setting_diffs, [range]);
}

#[test]
fn a_pinned_profile_is_measured_by_its_own_versions_defaults() {
    let c = ctx();
    install_opts(&c, "1.0.0", false, 400, None);
    let mut pinned = c.fx.paths.get_profile("default").unwrap();
    pinned.id = "pinned".into();
    pinned.enabled_mods.push("opts".into());
    c.fx.paths.save_profile(&pinned).unwrap();
    install_opts(&c, "1.1.0", true, 500, Some("alongside"));
    // In 1.0.0, on is a change and 400 is not; 1.1.0's defaults say the opposite.
    write_all(&settings_of(&c, "pinned"), true, 400);
    install_opts(&c, "1.2.0", true, 600, Some("alongside"));
    assert_eq!(
        stored(&settings_of(&c, "pinned")),
        [("ahead".to_string(), ConfigValue::Bool(true))]
    );
}
