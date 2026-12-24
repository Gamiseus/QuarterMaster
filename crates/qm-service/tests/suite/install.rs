#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Import safety: game-running refusals, install serialization and copy-then-swap replace.
use crate::support;
#[allow(unused_imports)]
use crate::support::FAKE_PID;
use qm_service::net::NetPolicy;
use qm_service::testing::{hold_install_lock, FakeProbe, RecordingSink};
use qm_service::{ConflictPolicy, ErrorKind, ImportRequest, LaunchRequest, Service};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const WAIT_INSTALL: &str = "Wait for the install to finish.";

struct Ctx {
    fx: support::Fixture,
    probe: Arc<FakeProbe>,
    svc: Service,
}

fn ctx() -> Ctx {
    let fx = support::Fixture::new();
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    Ctx { fx, probe, svc }
}

fn idle(svc: &Service) {
    assert!(svc.jobs().wait_idle(Duration::from_secs(20)));
}

/// Write a zip at `path` with `(name, contents)` entries.
fn write_zip(path: &Path, files: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (name, body) in files {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn mod_json(id: &str, version: &str) -> String {
    format!(r#"{{ "id": "{id}", "name": "{id}", "version": "{version}" }}"#)
}

fn toml(version: &str) -> String {
    format!("[manifest]\nversion = \"{version}\"\n")
}

/// A source folder holding one mod `id` at `version`.
fn mod_folder(c: &Ctx, id: &str, version: &str) -> PathBuf {
    let dir =
        c.fx.tmp
            .path()
            .join("incoming")
            .join(format!("{id}-{version}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mod.json"), mod_json(id, version)).unwrap();
    std::fs::write(dir.join("qm.toml"), toml(version)).unwrap();
    dir
}

fn request(path: PathBuf, policy: Option<ConflictPolicy>) -> ImportRequest {
    ImportRequest {
        path,
        allow_unmanaged: false,
        selected_mod_ids: None,
        conflict_policy: policy,
    }
}

fn versions(c: &Ctx, id: &str) -> Vec<String> {
    let mut v =
        c.fx.paths
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == id)
            .map(|m| m.installed_versions)
            .unwrap_or_default();
    v.sort();
    v
}

fn enable_in_default(c: &Ctx, id: &str, pin: Option<&str>) {
    let mut prof = c.fx.paths.get_profile("default").unwrap();
    if !prof.enabled_mods.iter().any(|m| m == id) {
        prof.enabled_mods.push(id.into());
    }
    if let Some(v) = pin {
        prof.pinned_versions.insert(id.into(), v.into());
    }
    c.fx.paths.save_profile(&prof).unwrap();
}

#[test]
fn inspect_multi_mod_zip_lists_candidates() {
    let c = ctx();
    let zip = c.fx.tmp.path().join("pack.zip");
    write_zip(
        &zip,
        &[
            ("pack/alpha/mod.json", &mod_json("alpha", "1.0.0")),
            ("pack/alpha/qm.toml", &toml("1.0.0")),
            ("pack/beta/mod.json", &mod_json("beta", "2.0.0")),
            ("pack/beta/qm.toml", &toml("2.0.0")),
        ],
    );
    let mut ids: Vec<String> = c
        .svc
        .mod_import_inspect(&zip, false)
        .unwrap()
        .into_iter()
        .map(|cand| cand.manifest.id)
        .collect();
    ids.sort();
    assert_eq!(ids, vec!["alpha".to_string(), "beta".to_string()]);
}

#[test]
fn inspect_without_manifest_errors_unless_unmanaged() {
    let c = ctx();
    let zip = c.fx.tmp.path().join("loose.zip");
    write_zip(
        &zip,
        &[("readme.txt", "hello"), ("main_patch.lua", "x = 1")],
    );
    let err = c.svc.mod_import_inspect(&zip, false).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(err.message.contains("No `qm.toml`"), "{}", err.message);

    let cands = c.svc.mod_import_inspect(&zip, true).unwrap();
    assert_eq!(cands.len(), 1);
}

#[test]
fn import_refused_while_running() {
    let c = ctx();
    let src = mod_folder(&c, "gamma", "1.0.0");
    c.probe.set_running(Some(FAKE_PID));
    let err = c.svc.mod_import(request(src, None)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning);
    assert!(c.svc.jobs().list().is_empty());
}

#[test]
fn catalog_install_refused_while_running() {
    let c = ctx();
    c.probe.set_running(Some(FAKE_PID));
    // The policy allows the (unused) local URL, so only the running game refuses it.
    let svc = c
        .svc
        .clone()
        .with_net(support::http::local_policy("http://127.0.0.1:1"));
    let err = svc
        .catalog_install("http://127.0.0.1:1/mod.zip", None)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning);
    assert!(c.svc.jobs().list().is_empty());
}

#[test]
fn launch_refused_while_install_runs() {
    let c = ctx();
    let src = mod_folder(&c, "delta", "1.0.0");
    let gate = hold_install_lock(&c.svc);
    c.svc.mod_import(request(src, None)).unwrap();
    let err = c
        .svc
        .game_launch(LaunchRequest {
            profile_id: "default".into(),
            method: None,
            without_mods: false,
            without_backup: false,
        })
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(err.message, WAIT_INSTALL);
    assert!(!c.svc.game_status().is_busy());
    drop(gate);
    idle(&c.svc);
    assert_eq!(versions(&c, "delta"), vec!["1.0.0".to_string()]);
}

#[test]
fn uninstall_refused_while_install_runs() {
    let c = ctx();
    c.fx.add_mod("probe", "1.0.0", &toml("1.0.0"));
    let gate = hold_install_lock(&c.svc);
    // The held lock alone (no job yet) already refuses.
    let err = c.svc.mod_uninstall("probe").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(err.message, WAIT_INSTALL);

    let src = mod_folder(&c, "epsilon", "1.0.0");
    c.svc.mod_import(request(src, None)).unwrap();
    assert!(!c.svc.jobs().list().is_empty());
    let err = c.svc.mod_uninstall("probe").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    drop(gate);
    idle(&c.svc);
    c.svc.mod_uninstall("probe").unwrap();
    assert!(versions(&c, "probe").is_empty());
    assert_eq!(versions(&c, "epsilon"), vec!["1.0.0".to_string()]);
}

#[test]
fn replace_keeps_old_version_when_copy_fails() {
    let c = ctx();
    c.fx.add_mod("omega", "1.0.0", &toml("1.0.0"));
    let staging = c.fx.paths.library_dir.join(".qm-staging");
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(staging.join("omega-2.0.0"), b"blocker").unwrap();

    let src = mod_folder(&c, "omega", "2.0.0");
    let err =
        c.fx.paths
            .import_mod_from_path_with_options(&src, None, false, None, Some("replace".into()))
            .unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(versions(&c, "omega"), vec!["1.0.0".to_string()]);
    assert!(!staging.join("omega-2.0.0").exists());
}

#[test]
fn replace_removes_old_versions_and_stages_nothing() {
    let c = ctx();
    c.fx.add_mod("omega", "1.0.0", &toml("1.0.0"));
    let src = mod_folder(&c, "omega", "2.0.0");
    c.svc
        .mod_import(request(src, Some(ConflictPolicy::Replace)))
        .unwrap();
    idle(&c.svc);
    assert_eq!(versions(&c, "omega"), vec!["2.0.0".to_string()]);
    let staging = c.fx.paths.library_dir.join(".qm-staging");
    assert!(!staging.join("omega-2.0.0").exists());
}

#[test]
fn upgrade_removes_the_old_version_and_unpins() {
    let c = ctx();
    c.fx.add_mod("theta", "1.0.0", &toml("1.0.0"));
    enable_in_default(&c, "theta", Some("1.0.0"));
    let src = mod_folder(&c, "theta", "2.0.0");
    c.svc
        .mod_import(request(src, Some(ConflictPolicy::Upgrade)))
        .unwrap();
    idle(&c.svc);
    assert_eq!(versions(&c, "theta"), vec!["2.0.0".to_string()]);
    let prof = c.fx.paths.get_profile("default").unwrap();
    assert!(!prof.pinned_versions.contains_key("theta"));
}

#[test]
fn upgrade_keeps_a_version_a_profile_is_pinned_to() {
    let c = ctx();
    c.fx.add_mod("kappa", "1.0.0", &toml("1.0.0"));
    enable_in_default(&c, "kappa", None);
    // Alongside: the profile stays on 1.0.0 while 1.5.0 is installed too.
    for (version, policy) in [
        ("1.5.0", ConflictPolicy::InstallAlongside),
        ("2.0.0", ConflictPolicy::Upgrade),
    ] {
        let src = mod_folder(&c, "kappa", version);
        c.svc.mod_import(request(src, Some(policy))).unwrap();
        idle(&c.svc);
    }
    // 1.5.0 was in no profile's use, so the upgrade took its place; 1.0.0 is still pinned.
    assert_eq!(
        versions(&c, "kappa"),
        vec!["1.0.0".to_string(), "2.0.0".to_string()]
    );
    let prof = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(
        prof.pinned_versions.get("kappa").map(String::as_str),
        Some("1.0.0")
    );
}

#[test]
fn installing_an_older_version_as_the_one_to_use_removes_the_newer() {
    let c = ctx();
    c.fx.add_mod("lambda", "2.0.0", &toml("2.0.0"));
    enable_in_default(&c, "lambda", None);
    let src = mod_folder(&c, "lambda", "1.0.0");
    c.svc
        .mod_import(request(src, Some(ConflictPolicy::Upgrade)))
        .unwrap();
    idle(&c.svc);
    assert_eq!(versions(&c, "lambda"), vec!["1.0.0".to_string()]);
}

#[test]
fn replace_drops_a_pin_to_a_removed_version() {
    let c = ctx();
    c.fx.add_mod("mu", "1.0.0", &toml("1.0.0"));
    enable_in_default(&c, "mu", None);
    for (version, policy) in [
        ("1.5.0", ConflictPolicy::InstallAlongside),
        ("2.0.0", ConflictPolicy::Replace),
    ] {
        let src = mod_folder(&c, "mu", version);
        c.svc.mod_import(request(src, Some(policy))).unwrap();
        idle(&c.svc);
    }
    assert_eq!(versions(&c, "mu"), vec!["2.0.0".to_string()]);
    let prof = c.fx.paths.get_profile("default").unwrap();
    assert!(!prof.pinned_versions.contains_key("mu"));
}

/// The stored file copies under `library/.cas`.
fn stored_files(c: &Ctx) -> usize {
    let Ok(shards) = std::fs::read_dir(c.fx.paths.library_dir.join(".cas")) else {
        return 0;
    };
    shards
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| std::fs::read_dir(e.path()).ok())
        .map(|rd| rd.filter_map(Result::ok).count())
        .sum()
}

#[test]
fn stored_copies_of_a_removed_version_are_deleted() {
    let c = ctx();
    c.fx.add_mod("nu", "1.0.0", &toml("1.0.0"));
    let before = stored_files(&c);
    assert!(before > 0);
    // 2.0.0 has other content: its copies are added, and those of 1.0.0 go with it.
    let src = mod_folder(&c, "nu", "2.0.0");
    c.svc
        .mod_import(request(src, Some(ConflictPolicy::Upgrade)))
        .unwrap();
    idle(&c.svc);
    assert_eq!(versions(&c, "nu"), vec!["2.0.0".to_string()]);
    assert_eq!(stored_files(&c), before);
    c.svc.mod_uninstall("nu").unwrap();
    assert_eq!(stored_files(&c), 0);
    assert!(!c.fx.paths.library_dir.join("nu").exists());
}

#[test]
fn alongside_pins_enabling_profiles_to_old() {
    let c = ctx();
    c.fx.add_mod("iota", "1.0.0", &toml("1.0.0"));
    enable_in_default(&c, "iota", None);
    let src = mod_folder(&c, "iota", "2.0.0");
    c.svc
        .mod_import(request(src, Some(ConflictPolicy::InstallAlongside)))
        .unwrap();
    idle(&c.svc);
    assert_eq!(
        versions(&c, "iota"),
        vec!["1.0.0".to_string(), "2.0.0".to_string()]
    );
    let prof = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(
        prof.pinned_versions.get("iota").map(String::as_str),
        Some("1.0.0")
    );
}
