#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::idle;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, JobKind, QmEvent, Scope, Service, SettingsPatch};
use std::sync::Arc;

struct Ctx {
    _guard: support::Exclusive,
    fx: support::Fixture,
    sink: Arc<RecordingSink>,
    svc: Service,
}

fn ctx() -> Ctx {
    let guard = support::exclusive();
    let fx = support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), Arc::new(FakeProbe::new()))
        .with_net(NetPolicy::deny_all());
    Ctx {
        _guard: guard,
        fx,
        sink,
        svc,
    }
}

fn invalidated(c: &Ctx, scope: Scope) -> bool {
    c.sink
        .events()
        .iter()
        .any(|e| matches!(e, QmEvent::Invalidated { scope: s } if *s == scope))
}

fn theme(t: &str) -> SettingsPatch {
    SettingsPatch {
        theme: Some(t.to_string()),
        ..Default::default()
    }
}

#[test]
fn theme_must_be_system_dark_or_light() {
    let c = ctx();
    for bad in ["field_command", "modern_slate", "", "Dark"] {
        assert_eq!(
            c.svc.settings_update(theme(bad)).unwrap_err().kind,
            ErrorKind::InvalidInput,
            "{bad:?}"
        );
    }
    for good in ["system", "dark", "light"] {
        assert_eq!(c.svc.settings_update(theme(good)).unwrap().theme, good);
    }

    // A stored legacy value still loads; the UI treats it as system.
    let mut s = c.fx.paths.load_settings();
    s.theme = "field_command".to_string();
    c.fx.paths.save_settings(&s).unwrap();
    assert_eq!(c.svc.settings_get().theme, "field_command");

    // A settings file without a theme gets the new default.
    let mut raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&c.fx.paths.settings_file).unwrap()).unwrap();
    raw.as_object_mut().unwrap().remove("theme");
    std::fs::write(&c.fx.paths.settings_file, raw.to_string()).unwrap();
    assert_eq!(c.svc.settings_get().theme, "system");
    idle(&c.svc);
}

#[test]
fn save_dir_change_invalidates_saves() {
    let c = ctx();
    let same = c.fx.save_dir.clone();
    c.svc
        .settings_update(SettingsPatch {
            save_dir_path: Some(same),
            ..Default::default()
        })
        .unwrap();
    assert!(!invalidated(&c, Scope::Saves), "unchanged path");

    let other = c.fx.tmp.path().join("other-save");
    std::fs::create_dir_all(&other).unwrap();
    c.sink.clear();
    c.svc
        .settings_update(SettingsPatch {
            save_dir_path: Some(other.clone()),
            ..Default::default()
        })
        .unwrap();
    assert!(invalidated(&c, Scope::Saves));
    assert_eq!(c.fx.paths.load_settings().save_dir_path, Some(other));

    // A workspace change re-runs the mod warm-up.
    let ws = c.fx.tmp.path().join("other-workspace");
    std::fs::create_dir_all(&ws).unwrap();
    idle(&c.svc);
    c.sink.clear();
    c.svc
        .settings_update(SettingsPatch {
            workspace_mods_dir: Some(ws),
            ..Default::default()
        })
        .unwrap();
    idle(&c.svc);
    assert!(c.sink.events().iter().any(|e| matches!(
        e,
        QmEvent::JobFinished {
            kind: JobKind::WarmMods,
            ..
        }
    )));

    // The write is atomic: no temp file is left next to settings.json.
    let dir = c.fx.paths.settings_file.parent().unwrap();
    let leftovers: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn workspace_is_only_suggested_never_guessed_or_saved() {
    let c = ctx();
    let ws = c.fx.tmp.path().join("MnB-Mods-env");
    std::fs::create_dir_all(&ws).unwrap();
    std::env::set_var("QM_WORKSPACE_DIR", &ws);
    // The folder that is set is what detection reports.
    let set = c.svc.paths_auto_detect().workspace_mods_dir;
    let mut s = c.fx.paths.load_settings();
    assert_eq!(set, s.workspace_mods_dir);
    s.workspace_mods_dir = None;
    c.fx.paths.save_settings(&s).unwrap();
    let detected = c.svc.paths_auto_detect();
    let loaded = c.fx.paths.load_settings().workspace_mods_dir;
    std::env::remove_var("QM_WORKSPACE_DIR");

    // With none set, a folder beside the data is suggested: not the environment's, not made.
    let suggested = detected.workspace_mods_dir.clone().unwrap();
    assert_eq!(suggested, c.svc.default_workspace_dir());
    assert!(suggested.ends_with("mod-workspace") && !suggested.exists());
    assert_eq!(loaded, None, "an unset workspace stays unset on load");
    // No vanilla meta has been written in this data dir, so no version is claimed.
    assert_eq!(detected.game_version, None);
    if let Some(save) = &detected.save_dir_path {
        assert!(save.is_dir(), "{}", save.display());
    }
}

#[test]
fn auto_update_settings_roundtrip() {
    let c = ctx();
    let view = c
        .svc
        .settings_update(SettingsPatch {
            auto_check_updates: Some(false),
            auto_install_updates: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert!(!view.auto_check_updates);
    assert!(view.auto_install_updates);
    let s = c.fx.paths.load_settings();
    assert!(!s.auto_check_updates);
    assert!(s.auto_install_updates);
}

#[test]
fn old_settings_json_loads_with_defaults() {
    let c = ctx();
    let raw = serde_json::json!({
        "game_exe_path": c.fx.game_exe,
        "save_dir_path": null,
        "workspace_mods_dir": null,
        "theme": "dark",
        "auto_update_mods": { "gcore": true }
    });
    std::fs::write(&c.fx.paths.settings_file, raw.to_string()).unwrap();
    let s = c.fx.paths.load_settings();
    assert_eq!(s.theme, "dark");
    assert!(s.auto_check_updates);
    assert!(!s.auto_install_updates);
    assert_eq!(s.auto_update_mods.get("gcore"), Some(&true));
}

#[test]
fn clearing_the_workspace_unsets_it() {
    let c = ctx();
    assert!(c.svc.settings_get().workspace_mods_dir.is_some());
    let view = c
        .svc
        .settings_update(SettingsPatch {
            clear_workspace_mods_dir: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(view.workspace_mods_dir, None);
    assert_eq!(c.fx.paths.load_settings().workspace_mods_dir, None);
    idle(&c.svc);
}

#[test]
fn per_mod_auto_update_is_set_and_removed() {
    let c = ctx();
    c.svc.mod_auto_update_set("gcore", Some(false)).unwrap();
    assert_eq!(
        c.svc.settings_get().auto_update_mods.get("gcore"),
        Some(&false)
    );
    assert!(invalidated(&c, Scope::Settings));
    c.svc.mod_auto_update_set("gcore", None).unwrap();
    assert!(!c.svc.settings_get().auto_update_mods.contains_key("gcore"));
    let err = c.svc.mod_auto_update_set("../x", Some(true)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
}

#[test]
fn workspace_sync_copies_workspace_mods_into_the_library() {
    let c = ctx();
    let ws = c.fx.paths.load_settings().workspace_mods_dir.unwrap();
    let dir = ws.join("field-radio");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mod.json"),
        r#"{"id":"field-radio","name":"Field Radio","version":"1.0.0"}"#,
    )
    .unwrap();
    std::fs::write(dir.join("qm.toml"), "[manifest]\nversion = \"1.0.0\"\n").unwrap();
    idle(&c.svc);
    c.sink.clear();

    c.svc.workspace_sync().unwrap();
    idle(&c.svc);
    let output = c.sink.events().into_iter().find_map(|e| match e {
        QmEvent::JobFinished {
            kind: JobKind::WorkspaceSync,
            error,
            output,
            ..
        } => {
            assert!(error.is_none(), "{error:?}");
            output
        }
        _ => None,
    });
    assert_eq!(output.as_deref(), Some("field-radio"));
    assert!(invalidated(&c, Scope::Mods));
}

#[test]
fn workspace_sync_needs_a_folder() {
    let c = ctx();
    c.svc
        .settings_update(SettingsPatch {
            clear_workspace_mods_dir: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        c.svc.workspace_sync().unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn appearance_settings_validate_and_roundtrip() {
    let c = ctx();
    let view = c.svc.settings_get();
    assert_eq!(view.color_vision, "standard");
    assert!(!view.high_contrast);
    assert_eq!(view.text_scale, 1.0);

    let view = c
        .svc
        .settings_update(SettingsPatch {
            color_vision: Some("deutan".into()),
            high_contrast: Some(true),
            text_scale: Some(1.375),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(view.color_vision, "deutan");
    assert!(view.high_contrast);
    assert_eq!(view.text_scale, 1.375);
    assert_eq!(c.fx.paths.load_settings().text_scale, 1.375);

    for bad in [0.875_f32, 1.8, 1.3] {
        let err = c
            .svc
            .settings_update(SettingsPatch {
                text_scale: Some(bad),
                ..Default::default()
            })
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::InvalidInput, "{bad}");
    }
    let err = c
        .svc
        .settings_update(SettingsPatch {
            color_vision: Some("sepia".into()),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    // A refused patch changes nothing.
    assert_eq!(c.fx.paths.load_settings().color_vision, "deutan");
}

#[test]
fn language_validates_and_roundtrips() {
    let c = ctx();
    assert_eq!(c.svc.settings_get().language, "");
    for good in ["de", "pt-BR", "zh-Hans", ""] {
        let view = c
            .svc
            .settings_update(SettingsPatch {
                language: Some(good.into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(view.language, good);
        assert_eq!(c.fx.paths.load_settings().language, good);
    }
    c.svc
        .settings_update(SettingsPatch {
            language: Some("fr".into()),
            ..Default::default()
        })
        .unwrap();
    for bad in ["DE", "german", "de_DE", "d", "de-", "../x", "de-BR-x-y"] {
        let err = c
            .svc
            .settings_update(SettingsPatch {
                language: Some(bad.into()),
                ..Default::default()
            })
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::InvalidInput, "{bad}");
    }
    assert_eq!(c.fx.paths.load_settings().language, "fr");
}

#[test]
fn old_token_in_settings_is_dropped_on_save() {
    let c = ctx();
    let raw = std::fs::read_to_string(&c.fx.paths.settings_file).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v["github_token"] = "ghp_oldtokenvalue0123456789".into();
    std::fs::write(&c.fx.paths.settings_file, v.to_string()).unwrap();
    c.svc
        .settings_update(SettingsPatch {
            theme: Some("dark".into()),
            ..Default::default()
        })
        .unwrap();
    let saved = std::fs::read_to_string(&c.fx.paths.settings_file).unwrap();
    assert!(!saved.contains("github_token"), "{saved}");
    assert!(!saved.contains("ghp_"));
}
