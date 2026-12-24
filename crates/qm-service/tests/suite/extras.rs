#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{self, PROBE_TOML};
use qm_manager::storage::{ModsSource, WindowSettings};
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::ops::extras::{FileViewKind, WINDOW_MOD_ID};
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Loadable, ModSummary, Service, SettingsPatch};
use std::sync::Arc;
use std::time::Duration;

fn service(paths: &QuarterMasterPaths) -> Service {
    Service::new(
        paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all())
}

fn warm(svc: &Service) {
    svc.warm_mods();
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
}

fn mods(svc: &Service) -> Vec<ModSummary> {
    match svc.mods_list() {
        Loadable::Ready(v) => v,
        Loadable::Loading => panic!("mods still loading"),
    }
}

#[test]
fn a_mod_colour_is_kept_and_cleared() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    assert_eq!(
        svc.mod_color_set("probe", Some(9)).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert_eq!(
        svc.mod_color_set("a/b", Some(2)).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let v = svc.mod_color_set("probe", Some(3)).unwrap();
    assert_eq!(v.mod_colors.get("probe"), Some(&3));
    assert_eq!(svc.settings_get().mod_colors.get("probe"), Some(&3));
    let v = svc.mod_color_set("probe", None).unwrap();
    assert!(v.mod_colors.is_empty());
}

#[test]
fn copies_of_unlinked_mods_folders_are_listed_and_deleted() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    assert!(svc.leftover_backups_list().is_empty());
    let copy = fx.paths.backups_dir.join("unlinked-mods-20261102-181455");
    std::fs::create_dir_all(copy.join("OldTest")).unwrap();
    std::fs::write(copy.join("OldTest").join("a.lua"), "12345").unwrap();
    // Not a copy of a Mods folder: never listed, never deletable through this.
    let other = fx.paths.backups_dir.join("saves-keep");
    std::fs::create_dir_all(&other).unwrap();

    let list = svc.leftover_backups_list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "unlinked-mods-20261102-181455");
    assert_eq!(list[0].size_bytes, 5);
    assert_eq!(list[0].file_count, 1);
    assert_eq!(list[0].contents, vec!["OldTest".to_string()]);

    for bad in ["saves-keep", "..", "unlinked-mods-x/..", ""] {
        assert_eq!(
            svc.leftover_backup_delete(bad).unwrap_err().kind,
            ErrorKind::InvalidInput,
            "{bad:?}"
        );
    }
    assert_eq!(
        svc.leftover_backup_delete("unlinked-mods-none")
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    svc.leftover_backup_delete("unlinked-mods-20261102-181455")
        .unwrap();
    assert!(!copy.exists());
    assert!(other.is_dir());
    assert!(svc.leftover_backups_list().is_empty());
}

/// A real `Mods` folder found at launch is copied under another name than one found when the
/// game folder is cleaned: both are listed, newest first, and can be deleted.
#[test]
fn copies_of_a_mods_folder_made_at_launch_are_listed_too() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    let old = fx.game_dir.join("Mods").join("OldTest");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("a.lua"), "12345").unwrap();
    let dll = fx.tmp.path().join("test_winmm.dll");
    std::fs::write(&dll, "dll").unwrap();
    fx.paths.deploy_profile_to_game("default", &dll).unwrap();

    let list = svc.leftover_backups_list();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].contents, vec!["OldTest".to_string()]);
    let launched = list[0].name.clone();
    for name in [
        "unlinked-mods-20200101-000000",
        "unlinked-mods-29990101-000000",
    ] {
        std::fs::create_dir_all(fx.paths.backups_dir.join(name)).unwrap();
    }
    let names: Vec<String> = svc
        .leftover_backups_list()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(
        names,
        [
            "unlinked-mods-29990101-000000",
            launched.as_str(),
            "unlinked-mods-20200101-000000",
        ]
    );
    svc.leftover_backup_delete(&launched).unwrap();
    assert!(!fx.paths.backups_dir.join(&launched).exists());
}

#[test]
fn a_game_file_and_a_mod_file_can_be_viewed() {
    let fx = support::Fixture::new();
    let src = fx.add_mod("probe", "1.0.0", PROBE_TOML);
    std::fs::create_dir_all(src.join("assets").join("sprites")).unwrap();
    let svc = service(&fx.paths);
    warm(&svc);

    let main = svc.file_view("vanilla", "main.lua").unwrap();
    assert_eq!(main.kind, FileViewKind::Text);
    assert!(main.text.unwrap().contains("gameVersion"));
    assert_eq!(
        svc.file_view("vanilla", "nope.lua").unwrap_err().kind,
        ErrorKind::NotFound
    );

    let toml = svc.file_view("probe", "qm.toml").unwrap();
    assert_eq!(toml.kind, FileViewKind::Text);
    assert!(toml.text.unwrap().contains("[manifest]"));

    for bad in ["../settings.json", "C:/Windows/win.ini", "/etc/passwd", ""] {
        for source in ["vanilla", "probe"] {
            assert_eq!(
                svc.file_view(source, bad).unwrap_err().kind,
                ErrorKind::InvalidInput,
                "{source} {bad:?}"
            );
        }
    }
    assert_eq!(
        svc.file_view("no_such_mod", "qm.toml").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn a_readme_image_is_read_from_the_mods_own_folder_only() {
    let fx = support::Fixture::new();
    fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let dir = fx.paths.list_installed_mods()[0].install_path.clone();
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join("docs").join("my map.png"), [1u8, 2, 3]).unwrap();
    std::fs::write(dir.join("shot.bmp"), [1u8]).unwrap();
    std::fs::write(dir.join("big.jpg"), vec![0u8; 2 * 1024 * 1024 + 1]).unwrap();
    let outside = fx.tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("private.png"), [9u8]).unwrap();
    qm_manager::profiles::create_dir_junction_or_copy(&outside, &dir.join("linked")).unwrap();
    let svc = service(&fx.paths);
    warm(&svc);

    assert_eq!(
        svc.mod_readme_image("probe", "./docs/my map.png")
            .unwrap()
            .as_deref(),
        Some("data:image/png;base64,AQID")
    );
    for none in ["docs/gone.png", "shot.bmp", "big.jpg", "docs", "qm.toml"] {
        assert_eq!(svc.mod_readme_image("probe", none).unwrap(), None, "{none}");
    }
    if qm_manager::profiles::is_reparse_point(&dir.join("linked")) {
        assert_eq!(
            svc.mod_readme_image("probe", "linked/private.png").unwrap(),
            None
        );
    }
    for bad in ["../settings.json", "C:/x.png", "/x.png", ""] {
        assert_eq!(
            svc.mod_readme_image("probe", bad).unwrap_err().kind,
            ErrorKind::InvalidInput,
            "{bad:?}"
        );
    }
    assert_eq!(
        svc.mod_readme_image("../probe", "a.png").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert_eq!(
        svc.mod_readme_image("no_such_mod", "a.png")
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn a_conflict_is_dismissed_and_shown_again_per_profile() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    let active = fx.paths.load_settings().active_profile_id;
    svc.conflict_dismiss("shadowed:includes/ser.lua", true)
        .unwrap();
    svc.conflict_dismiss("shadowed:includes/ser.lua", true)
        .unwrap();
    assert_eq!(
        svc.profile_get(&active).unwrap().dismissed_conflicts,
        vec!["shadowed:includes/ser.lua".to_string()]
    );
    svc.conflict_dismiss("shadowed:includes/ser.lua", false)
        .unwrap();
    assert!(svc
        .profile_get(&active)
        .unwrap()
        .dismissed_conflicts
        .is_empty());
    assert_eq!(
        svc.conflict_dismiss("", true).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn a_profile_can_use_an_older_installed_version() {
    let fx = support::Fixture::new();
    fx.add_mod("probe", "1.0.0", PROBE_TOML);
    // A second version, installed beside the first.
    let dir = fx.tmp.path().join("src_mods").join("probe-2.0.0");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mod.json"),
        r#"{ "id": "probe", "name": "probe", "version": "2.0.0" }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("qm.toml"),
        "[manifest]
version = \"2.0.0\"
",
    )
    .unwrap();
    fx.paths
        .import_mod_from_path_with_options(&dir, None, false, None, Some("alongside".into()))
        .unwrap();
    let svc = service(&fx.paths);
    warm(&svc);
    assert_eq!(
        mods(&svc)[0].installed_versions,
        vec!["2.0.0".to_string(), "1.0.0".to_string()]
    );
    svc.mod_set_enabled("probe", true).unwrap();
    // Whatever an earlier import pinned, the newest is used once asked for.
    svc.mod_version_set("probe", None).unwrap();
    assert_eq!(mods(&svc)[0].version, "2.0.0");

    let s = svc.mod_version_set("probe", Some("1.0.0".into())).unwrap();
    assert_eq!(s.version, "1.0.0");
    assert_eq!(mods(&svc)[0].version, "1.0.0");
    let active = fx.paths.load_settings().active_profile_id;
    let staged = fx
        .paths
        .profiles_dir
        .join(&active)
        .join("Mods")
        .join("probe");
    assert!(std::fs::read_to_string(staged.join("mod.json"))
        .unwrap()
        .contains("1.0.0"));

    assert_eq!(
        svc.mod_version_set("probe", Some("9.9.9".into()))
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    // The newest needs no pin.
    svc.mod_version_set("probe", Some("2.0.0".into())).unwrap();
    assert!(!svc
        .profile_get(&active)
        .unwrap()
        .pinned_versions
        .contains_key("probe"));
    assert_eq!(mods(&svc)[0].version, "2.0.0");
}

#[test]
fn one_installed_version_can_be_removed() {
    let fx = support::Fixture::new();
    fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let dir = fx.tmp.path().join("probe2");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mod.json"),
        r#"{ "id": "probe", "name": "probe", "version": "2.0.0" }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("qm.toml"),
        "[manifest]
version = \"2.0.0\"
",
    )
    .unwrap();
    fx.paths
        .import_mod_from_path_with_options(&dir, None, false, None, Some("alongside".into()))
        .unwrap();
    let svc = service(&fx.paths);
    warm(&svc);
    svc.mod_set_enabled("probe", true).unwrap();
    svc.mod_version_set("probe", Some("1.0.0".into())).unwrap();

    assert_eq!(
        svc.mod_version_remove("probe", "9.9.9").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        svc.mod_version_remove("probe", "../1.0.0")
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    // The version the profile uses goes: the profile is back on the newest, and staged so.
    svc.mod_version_remove("probe", "1.0.0").unwrap();
    warm(&svc);
    let lib = fx.paths.library_dir.join("probe");
    assert!(!lib.join("1.0.0").exists());
    assert!(lib.join("2.0.0").is_dir());
    assert_eq!(mods(&svc)[0].installed_versions, vec!["2.0.0".to_string()]);
    assert_eq!(mods(&svc)[0].version, "2.0.0");
    let active = fx.paths.load_settings().active_profile_id;
    assert!(!fx
        .paths
        .get_profile(&active)
        .unwrap()
        .pinned_versions
        .contains_key("probe"));
    let staged = fx
        .paths
        .profiles_dir
        .join(&active)
        .join("Mods")
        .join("probe");
    assert!(std::fs::read_to_string(staged.join("mod.json"))
        .unwrap()
        .contains("2.0.0"));
    // The last version is the mod itself.
    assert_eq!(
        svc.mod_version_remove("probe", "2.0.0").unwrap_err().kind,
        ErrorKind::Conflict
    );
}

#[test]
fn window_settings_become_a_mod_on_conf_lua() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    warm(&svc);
    let bad = WindowSettings {
        width: Some(10),
        ..Default::default()
    };
    assert_eq!(
        svc.window_settings_set(bad).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let dir = fx.paths.library_dir.join(WINDOW_MOD_ID).join("1.0.0");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let idle = || assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    let active = fx.paths.load_settings().active_profile_id;
    let enabled = || {
        svc.profile_get(&active)
            .unwrap()
            .enabled_mods
            .contains(&WINDOW_MOD_ID.to_string())
    };
    // The patch engine takes both patches: on conf.lua and on main.lua.
    let applies = || {
        svc.warm_vanilla();
        idle();
        support::idle(&svc);
        let Loadable::Ready(sim) = svc.simulation_get() else {
            panic!("no simulation");
        };
        for file in ["conf.lua", "main.lua"] {
            assert!(sim.files.contains(&file.to_string()), "{:?}", sim.files);
        }
        assert_eq!(sim.applied_patches, sim.total_patches);
        assert!(sim.total_patches >= 2);
    };

    // Without Sharp picture VSync and the monitor count, and the size does not.
    let mut w = WindowSettings {
        width: Some(1920),
        height: Some(1080),
        resizable: Some(true),
        vsync: Some(false),
        display: Some(2),
        ..Default::default()
    };
    let view = svc.window_settings_set(w.clone()).unwrap();
    assert_eq!(view.window, w);
    idle();
    let lua = read("window.lua");
    assert!(
        lua.contains("t.window.vsync = 0") && lua.contains("t.window.display = 2"),
        "{lua}"
    );
    assert!(
        !lua.contains("width") && !lua.contains("resizable"),
        "{lua}"
    );
    assert_eq!(
        read("window_mode.lua"),
        qm_manager::storage::WINDOW_MODE_LUA
    );
    assert!(enabled());
    assert!(mods(&svc).iter().any(|m| m.id == WINDOW_MOD_ID));
    applies();

    w.sharp = Some(true);
    svc.window_settings_set(w).unwrap();
    idle();
    let lua = read("window.lua");
    for line in [
        "t.window.width = 1920",
        "t.window.height = 1080",
        "t.window.resizable = true",
        "t.window.vsync = 0",
    ] {
        assert!(lua.contains(line), "{line}\n{lua}");
    }
    assert!(!dir.join("window_mode.lua").exists());
    applies();

    // At a start the mod stays as it is; one an older QuarterMaster wrote is written again.
    let restart = || {
        drop(svc.start());
        idle();
    };
    std::fs::write(dir.join("untouched"), "").unwrap();
    restart();
    assert!(dir.join("untouched").exists());
    std::fs::write(dir.join("sharp_window.lua"), "-- the last version's\n").unwrap();
    restart();
    assert!(!dir.join("untouched").exists());
    assert_eq!(
        read("sharp_window.lua"),
        qm_manager::storage::SHARP_WINDOW_LUA
    );
    assert!(enabled());

    // Settings of an older one with nothing left that changes the game: the mod goes.
    let mut s = fx.paths.load_settings();
    s.window = serde_json::from_str(
        r#"{ "width": 1920, "fullscreen": true, "fullscreen_type": "desktop", "borderless": false }"#,
    )
    .unwrap();
    fx.paths.save_settings(&s).unwrap();
    restart();
    assert!(!fx.paths.library_dir.join(WINDOW_MOD_ID).exists());
    assert!(!enabled());

    // Every value back to the game's.
    let vsync = WindowSettings {
        vsync: Some(true),
        ..Default::default()
    };
    svc.window_settings_set(vsync).unwrap();
    idle();
    assert!(dir.is_dir() && enabled());
    let view = svc.window_settings_set(WindowSettings::default()).unwrap();
    assert!(view.window.is_empty());
    assert!(!fx.paths.library_dir.join(WINDOW_MOD_ID).exists());
    assert!(!enabled());
}

#[test]
fn a_missing_workspace_folder_is_made() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    let ws = fx.tmp.path().join("new").join("workspace");
    assert!(!ws.exists());
    let view = svc
        .settings_update(SettingsPatch {
            workspace_mods_dir: Some(ws.clone()),
            ..Default::default()
        })
        .unwrap();
    assert!(ws.is_dir());
    assert_eq!(view.workspace_mods_dir, Some(ws));
    assert!(!view.workspace_mode);
}

#[test]
fn workspace_mode_runs_the_workspace_folders_with_their_own_profiles() {
    let fx = support::Fixture::new();
    fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let dev = ws.join("DevMod");
    std::fs::create_dir_all(&dev).unwrap();
    std::fs::write(
        dev.join("mod.json"),
        r#"{ "id": "dev_mod", "name": "Dev Mod", "version": "0.1.0" }"#,
    )
    .unwrap();
    std::fs::write(dev.join("qm.toml"), "[manifest]\nversion = \"0.1.0\"\n").unwrap();
    // A full game dump lives in the same folder and is never a mod.
    std::fs::create_dir_all(ws.join("_game_dump").join("assets").join("sprites")).unwrap();

    let svc = service(&fx.paths);
    svc.mods_source_set(ModsSource::Workspace).unwrap();
    // The launcher starts again: the paths are resolved anew.
    let data = fx.paths.root_dir.clone();
    let dev_paths = QuarterMasterPaths::resolve(Some(&data));
    assert!(dev_paths.workspace_mode);
    assert_ne!(dev_paths.library_dir, fx.paths.library_dir);
    assert_ne!(dev_paths.profiles_dir, fx.paths.profiles_dir);
    let dev_svc = service(&dev_paths);
    assert!(dev_svc.settings_get().workspace_mode);
    warm(&dev_svc);
    let list = mods(&dev_svc);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].id, "dev_mod");
    assert!(list[0].is_workspace_linked);

    // The game runs the folder itself: an edit is there without a sync.
    std::fs::write(dev.join("note.txt"), "edited").unwrap();
    let linked = dev_paths.library_dir.join("dev_mod").join("0.1.0");
    assert_eq!(
        std::fs::read_to_string(linked.join("note.txt")).unwrap(),
        "edited"
    );

    // A workspace mod is removed in the folder, never by the launcher.
    assert_eq!(
        dev_svc.mod_uninstall("dev_mod").unwrap_err().kind,
        ErrorKind::Conflict
    );
    dev_svc.mod_set_enabled("dev_mod", true).unwrap();
    assert!(dev.join("qm.toml").is_file());
    // The folder cannot change while it is in use.
    assert_eq!(
        dev_svc
            .settings_update(SettingsPatch {
                clear_workspace_mods_dir: Some(true),
                ..Default::default()
            })
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );

    // Back to the library: its mods and its profile are as they were.
    dev_svc.mods_source_set(ModsSource::Library).unwrap();
    let lib_paths = QuarterMasterPaths::resolve(Some(&data));
    assert!(!lib_paths.workspace_mode);
    let lib_svc = service(&lib_paths);
    warm(&lib_svc);
    let list = mods(&lib_svc);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "probe");
    let active = lib_paths.load_settings().active_profile_id;
    assert!(!lib_svc
        .profile_get(&active)
        .unwrap()
        .enabled_mods
        .contains(&"dev_mod".to_string()));
    // Nothing in the workspace folder was removed.
    assert!(dev.join("mod.json").is_file());
    assert!(dev.join("note.txt").is_file());
}

#[test]
fn the_files_of_a_mod_are_listed() {
    let fx = support::Fixture::new();
    fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let svc = service(&fx.paths);
    warm(&svc);
    let src = fx.paths.library_dir.join("probe").join("1.0.0");
    assert!(src.join("qm.toml").is_file());
    std::fs::create_dir_all(src.join("assets").join("sprites")).unwrap();
    std::fs::write(src.join("assets").join("sprites").join("a.png"), [0u8; 7]).unwrap();
    std::fs::create_dir_all(src.join(".git")).unwrap();
    std::fs::write(src.join(".git").join("HEAD"), "ref").unwrap();

    let list = svc.mod_files("probe").unwrap();
    let paths: Vec<&str> = list.files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"qm.toml"), "{paths:?}");
    assert!(paths.contains(&"assets/sprites/a.png"), "{paths:?}");
    assert!(!paths.iter().any(|p| p.starts_with('.')), "{paths:?}");
    let mut sorted = paths.clone();
    sorted.sort_by_key(|p| p.to_ascii_lowercase());
    assert_eq!(paths, sorted);
    assert_eq!(list.total_files as usize, list.files.len());
    assert_eq!(
        list.total_bytes,
        list.files.iter().map(|f| f.size_bytes).sum::<u64>()
    );
    let png = list
        .files
        .iter()
        .find(|f| f.path.ends_with("a.png"))
        .unwrap();
    assert_eq!(png.size_bytes, 7);
    // Every listed file opens in the viewer.
    assert!(svc.file_view("probe", "assets/sprites/a.png").is_ok());

    assert_eq!(
        svc.mod_files("no_such_mod").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        svc.mod_files("../probe").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}
