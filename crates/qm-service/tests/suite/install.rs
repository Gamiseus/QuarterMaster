#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Import safety: game-running refusals, install serialization and copy-then-swap replace.
use crate::support;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ConflictPolicy, ImportRequest, Service};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

struct Ctx {
    fx: support::Fixture,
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
    Ctx { fx, svc }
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
