use super::*;
use crate::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Target};
use std::path::PathBuf;

const MAIN: &str = "local x = 1\nfunction love.load()\nend\n";
const EXTERNAL: &str = "local a = 1\nfunction uploadScoresHelper(handle, scorez)\n  send()\nend\n";

fn launch(identity: Option<&str>) -> LaunchConfig {
    LaunchConfig {
        save_identity_override: identity.map(str::to_string),
        ..Default::default()
    }
}

fn pattern(
    id: &str,
    target: &str,
    pattern: &str,
    position: InsertPosition,
    payload: &str,
) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: pattern.to_string(),
        position,
        target: Target::Single(target.to_string()),
        payload: payload.to_string(),
        match_indent: false,
        times: None,
        overwrite: false,
        id: Some(id.to_string()),
        name: None,
        description: None,
        requires: Vec::new(),
        priority: None,
        before: Vec::new(),
        after: Vec::new(),
        on_failure: OnFailurePolicy::Warn,
        anchors: Vec::new(),
        sites: Vec::new(),
        stack: None,
        apply_as: None,
        mod_id: Some("mod_a".to_string()),
        disabled: false,
        qm: Default::default(),
    })
}

fn table(patches: Vec<Patch>) -> PatchTable {
    let mut t = PatchTable::default();
    for p in patches {
        if let Patch::Pattern(x) = &p {
            x.target.insert_into(&mut t.targets);
        }
        t.patches.push((p, 10, PathBuf::from("ModA/qm.toml")));
    }
    t
}

#[test]
fn simulate_buffer_equals_dll_transform() {
    let t = table(vec![
        pattern(
            "m",
            "main.lua",
            "local x = 1",
            InsertPosition::After,
            "-- mod",
        ),
        pattern(
            "e",
            "external.lua",
            "function uploadScoresHelper*",
            InsertPosition::Before,
            "-- e",
        ),
    ]);
    let prep = t.prepare();
    let cfg = launch(Some("mnb_save2"));
    for (file, text) in [("main.lua", MAIN), ("includes/external.lua", EXTERNAL)] {
        let (_, sim) = simulate_buffer(&t, &prep, &cfg, file, text).unwrap();
        for name in [format!("@{file}"), file.to_string()] {
            match dll_transform(&t, &prep, &cfg, &name, text, false) {
                DllOutcome::Patched { text, records, .. } => {
                    assert_eq!(text, sim.text, "{name}");
                    assert_eq!(
                        serde_json::to_string(&records).unwrap(),
                        serde_json::to_string(&sim.records).unwrap(),
                        "{name}"
                    );
                }
                other => panic!("{name}: {other:?}"),
            }
        }
    }
}
