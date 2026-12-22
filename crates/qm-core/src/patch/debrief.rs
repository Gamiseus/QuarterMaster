//! Debrief lines: a mod's own lines on the screens after a battle. Hooks under the title of the
//! Campaign's won debrief (`menuPage == 4`, "MISSION SUCCESSFUL"), under the tip of its lost
//! screen (`menuPage == 5`), on Classic's end screen (`menuPage == 10`) and on Trench mode's
//! after-action screen (`includes/trenchDebrief.lua`, under the summary's button once the
//! battle's card is settled) call `__qm_debrief_draw` (`debrief_runtime.lua`), which draws what
//! `QM.Debrief` handlers return. Added when a loaded mod lists `debrief_lines`.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::DEBRIEF_FEATURE;

/// (id, target, pattern, payload, times) for each hook.
pub const SITES: [(&str, &str, &str, &str, usize); 4] = [
    (
        "qm_debrief_won",
        "includes/drawFiles.lua",
        r#"(\n[ \t]*)(love\.graphics\.printf\(\{\{love\.math\.colorFromBytes\(255,255,255,uiFade\)\}, "MISSION SUCCESSFUL"\}, 0, 45, 1280, "center"\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("won") end"#,
        1,
    ),
    (
        "qm_debrief_lost",
        "includes/drawFiles.lua",
        r#"(\n[ \t]*)(love\.graphics\.printf\(\{\{love\.math\.colorFromBytes\(101, 24, 24,uiFade\)\}, tipText\}, 0, 400, 1280, "center"\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("lost") end"#,
        1,
    ),
    (
        "qm_debrief_classic",
        "includes/drawFiles.lua",
        r#"(\n[ \t]*)(love\.graphics\.printf\(\{\{love\.math\.colorFromBytes\(255,255,255,255\)\}, waveCountTxt\}, 50, 185, 1180, "center"\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("classic") end"#,
        1,
    ),
    (
        "qm_debrief_trench",
        "includes/trenchDebrief.lua",
        // (\x27 for the quotes: the launcher's message scan reads quoted text in raw strings too)
        r#"(\n[ \t]*)(UI\.button\(739,383,337,51,\x27RETURN TO TRENCH\x27,\x27gold\x27\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("trench") end"#,
        1,
    ),
];

/// Whether a loaded mod asks for debrief lines.
pub fn wanted(mods: &[ModMeta]) -> bool {
    mods.iter().any(|m| m.features.contains(DEBRIEF_FEATURE))
}

/// The four hooks, when debrief lines are wanted.
pub fn build_debrief_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !wanted(mods) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Debrief: a mod's lines on the screens after a battle",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Each hook matches the game's code once: right after the won debrief's title on page 4,
    /// the lost screen's tip on page 5, Classic's wave count on page 10, and Trench mode's
    /// summary button.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [DEBRIEF_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_debrief_patches(&[meta]);
        assert_eq!(patches.len(), 4);
        let mut texts: std::collections::HashMap<&str, crop::Rope> = Default::default();
        for (p, site) in patches.iter().zip(SITES.iter()) {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let target = site.1;
            let rope = texts.entry(target).or_insert_with(|| {
                let text = std::fs::read(base.join(target)).unwrap();
                crop::Rope::from(String::from_utf8_lossy(&text).as_ref())
            });
            let entry = p.apply(target, rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, 1, "{}: {:?}", site.0, entry.warnings);
        }
        let out = texts["includes/drawFiles.lua"].to_string();
        for (kind, page, after) in [
            (
                "won",
                "if(menuPage == 4) then",
                "\"MISSION SUCCESSFUL\"}, 0, 45, 1280",
            ),
            (
                "lost",
                "elseif(menuPage == 5) then",
                "tipText}, 0, 400, 1280",
            ),
            (
                "classic",
                "elseif(menuPage == 10) then",
                "waveCountTxt}, 50, 185, 1180",
            ),
        ] {
            let hook = out
                .find(&format!(
                    "if __qm_debrief_draw then __qm_debrief_draw(\"{kind}\") end"
                ))
                .unwrap_or_else(|| panic!("the {kind} hook"));
            // The last: drawState1's, the menus' (drawState0 checks page 4 and 10 first).
            let at = out.rfind(page).unwrap();
            let line = out.find(after).unwrap();
            let next = out[at + page.len()..]
                .find("elseif(menuPage ==")
                .map(|i| at + page.len() + i)
                .unwrap();
            assert!(
                at < line && line < hook && hook < next,
                "{kind}: on its page, after its line"
            );
        }
        let trench = texts["includes/trenchDebrief.lua"].to_string();
        let summary = trench.find("local function summary(lost)").unwrap();
        let button = trench.find("'RETURN TO TRENCH','gold')").unwrap();
        let hook = trench
            .find("if __qm_debrief_draw then __qm_debrief_draw(\"trench\") end")
            .expect("the trench hook");
        let end = summary + trench[summary..].find("\nend").unwrap();
        assert!(
            summary < button && button < hook && hook < end,
            "trench: in the summary, after its button"
        );
        assert!(build_debrief_patches(&[ModMeta::default()]).is_empty());
    }
}
