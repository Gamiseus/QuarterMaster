#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;

struct Ctx {
    _guard: support::Exclusive,
    fx: support::Fixture,
}

fn ctx() -> Ctx {
    let guard = support::exclusive();
    let fx = support::Fixture::new();
    Ctx { _guard: guard, fx }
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
