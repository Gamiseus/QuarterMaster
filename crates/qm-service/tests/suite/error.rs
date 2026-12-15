use crate::support;
use support::Fixture;

#[test]
fn fixture_never_points_at_real_game() {
    let fx = Fixture::new();
    let s = fx.paths.load_settings();
    assert!(s.game_exe_path.unwrap().starts_with(fx.tmp.path()));
    assert!(s.save_dir_path.unwrap().starts_with(fx.tmp.path()));
    assert!(s.workspace_mods_dir.unwrap().starts_with(fx.tmp.path()));
}
