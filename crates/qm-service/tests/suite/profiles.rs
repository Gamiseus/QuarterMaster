#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{ctx, PROBE_TOML};
use qm_service::{ErrorKind, NewProfile, Service};

fn new_profile(name: &str) -> NewProfile {
    NewProfile {
        name: name.into(),
        id: None,
        clone_from: None,
        linked_save_profile_id: None,
        description: Some("desc".into()),
    }
}

fn ids(svc: &Service) -> Vec<String> {
    svc.profiles_list().into_iter().map(|p| p.id).collect()
}

#[test]
fn create_rename_clone_delete_roundtrip() {
    let c = ctx();
    let a = c.svc.profile_create(new_profile("Alpha")).unwrap();
    assert_eq!(a.id, "alpha");
    assert_eq!(a.description, "desc");

    let r = c.svc.profile_rename("alpha", "Alpha Two").unwrap();
    assert_eq!(r.name, "Alpha Two");
    assert_eq!(c.svc.profile_get("alpha").unwrap().name, "Alpha Two");

    let b = c.svc.profile_clone("alpha", "Beta").unwrap();
    assert_eq!(b.id, "beta");
    assert_eq!(b.description, "desc");
    assert_eq!(b.linked_save_profile_id, a.linked_save_profile_id);
    let list = ids(&c.svc);
    assert!(list.contains(&"alpha".to_string()) && list.contains(&"beta".to_string()));

    c.svc.profile_delete("beta").unwrap();
    assert!(!ids(&c.svc).contains(&"beta".to_string()));
    assert_eq!(
        c.svc.profile_get("beta").unwrap_err().kind,
        ErrorKind::NotFound
    );
    let dup = NewProfile {
        id: Some("alpha".into()),
        ..new_profile("Other")
    };
    assert_eq!(
        c.svc.profile_create(dup).unwrap_err().kind,
        ErrorKind::Conflict
    );
}

#[test]
fn export_then_import_code_roundtrip() {
    let c = ctx();
    c.fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["probe".into()];
    def.mod_priorities.insert("probe".into(), 70);
    c.fx.paths.save_profile(&def).unwrap();

    let shared = c.svc.profile_export_code("default").unwrap();
    assert!(shared.code.starts_with("QM2-"));
    // Not in the mod index, but installed here: nothing to download.
    assert_eq!(shared.left_out, ["probe"]);
    let wait = || assert!(c.svc.jobs().wait_idle(std::time::Duration::from_secs(60)));
    c.svc
        .profile_import_code(&shared.code, "Imported".into(), None)
        .unwrap();
    wait();
    let imported = c.svc.profile_get("imported").unwrap();
    assert_eq!(imported.name, "Imported");
    assert_eq!(imported.enabled_mods, vec!["probe".to_string()]);
    assert_eq!(imported.mod_priorities.get("probe"), Some(&70));
    assert_eq!(
        imported.pinned_versions.get("probe").map(String::as_str),
        Some("1.0.0")
    );

    // The same name again is another profile, never the first one replaced.
    c.svc
        .profile_import_code(&shared.code, "Imported".into(), None)
        .unwrap();
    wait();
    assert!(c.svc.profile_get("imported-2").is_ok());
    for bad in ["nope", "", "QM2-!!"] {
        assert_eq!(
            c.svc
                .profile_import_code(bad, "x".into(), None)
                .unwrap_err()
                .kind,
            ErrorKind::InvalidInput
        );
    }
    assert_eq!(
        c.svc
            .profile_import_code(&shared.code, " ".into(), None)
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
}
