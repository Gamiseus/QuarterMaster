//! QuarterMaster's particle and decal layers (draw_runtime.lua). `drawState0`
//! (`includes/drawFiles.lua`) draws the decals, the particles and the top particles in three
//! loops over the game's lists. Each hook wraps one loop, as it stands after every mod's
//! patches inside it, in a function handed to `__qm_layer`: by default that runs it once, as
//! the game does, then draws QuarterMaster's own list of that layer; a taker (`QM.Draw.take`)
//! can run it over any list instead. The decal hook comes for a mod that lists `decals`, the
//! two particle hooks for one that lists `particles`.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::{DECALS_FEATURE, PARTICLES_FEATURE};

const TARGET: &str = "includes/drawFiles.lua";

/// (feature, id, pattern, payload) for each hook. A loop runs from its first line to the
/// first `end` at its own indent.
pub fn sites() -> [(&'static str, &'static str, &'static str, &'static str); 3] {
    [
        (
            DECALS_FEATURE,
            "qm_layer_decals",
            r"(  for n=1, #player\.deco, 1 do\r?\n(?s:.*?)\n  end)(\r?\n)",
            "  __qm_layer(\"decals\", function()\n${1}\n  end)${2}",
        ),
        (
            PARTICLES_FEATURE,
            "qm_layer_particles",
            r"(  for i=1, #player\.particles, 1 do\r?\n(?s:.*?)\n  end)(\r?\n)",
            "  __qm_layer(\"particles\", function()\n${1}\n  end)${2}",
        ),
        (
            PARTICLES_FEATURE,
            "qm_layer_top_particles",
            r"(    for i=1, #player\.topParticles, 1 do\r?\n(?s:.*?)\n    end)(\r?\n)",
            "    __qm_layer(\"top_particles\", function()\n${1}\n    end)${2}",
        ),
    ]
}

/// The hooks for the features the loaded mods list.
pub fn build_layer_patches(mods: &[ModMeta]) -> Vec<Patch> {
    sites()
        .into_iter()
        .filter(|(feature, ..)| mods.iter().any(|m| m.features.contains(*feature)))
        .map(|(_, id, pattern, payload)| {
            regex_patch_times(
                id,
                "QuarterMaster Draw: the game's particle and decal loops drawn through QM.Draw",
                TARGET,
                pattern,
                payload,
                1,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Each loop is wrapped once, whole: what follows it in the game's file stays outside.
    #[test]
    fn hooks_fit_the_games_code() {
        let file = qm_schema::dev_decompile!().join(TARGET);
        if !file.is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [DECALS_FEATURE.to_string(), PARTICLES_FEATURE.to_string()]
                .into_iter()
                .collect(),
            ..ModMeta::default()
        };
        let patches = build_layer_patches(&[meta]);
        assert_eq!(patches.len(), 3);
        let mut text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        for (p, (_, id, ..)) in patches.iter().zip(sites()) {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p.apply(TARGET, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, 1, "{id}: {:?}", entry.warnings);
            text = rope.to_string();
        }
        let after = |open: &str, next: &str| {
            let at = text.find(open).expect(open);
            let close = text[at..].find("end)").unwrap() + at;
            let follows = text[at..].find(next).unwrap() + at;
            assert!(close < follows, "{open}: the wrap ends before {next}");
        };
        after(
            "__qm_layer(\"decals\", function()",
            "if not Mazocore.active(player) then",
        );
        after(
            "__qm_layer(\"particles\", function()",
            "for i, circle in ipairs(player.waterCircles) do",
        );
        after(
            "__qm_layer(\"top_particles\", function()",
            "if landingTime then",
        );
        let decals = text.find("__qm_layer(\"decals\"").unwrap();
        assert!(text[decals..decals + 600].contains("love.graphics.draw(frame, deco.x"));
        let only = ModMeta {
            features: [DECALS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        assert_eq!(build_layer_patches(&[only]).len(), 1);
        assert!(build_layer_patches(&[ModMeta::default()]).is_empty());
    }

    /// The wrapped file still compiles: each loop is a function body.
    #[test]
    fn wrapped_file_compiles() {
        let file = qm_schema::dev_decompile!().join(TARGET);
        let Ok(bytes) = std::fs::read(&file) else {
            eprintln!("skipping: decompiled game sources not found");
            return;
        };
        let Some(lua) = ["luajit", "lua5.1", "lua"]
            .into_iter()
            .find(|exe| std::process::Command::new(exe).arg("-v").output().is_ok())
        else {
            eprintln!("skipping: needs a Lua interpreter");
            return;
        };
        let meta = ModMeta {
            features: [DECALS_FEATURE.to_string(), PARTICLES_FEATURE.to_string()]
                .into_iter()
                .collect(),
            ..ModMeta::default()
        };
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        for p in build_layer_patches(&[meta]) {
            let Patch::Regex(p) = p else { panic!() };
            let mut rope = crop::Rope::from(text.as_str());
            p.apply(TARGET, &mut rope, Path::new("test")).unwrap();
            text = rope.to_string();
        }
        let path = std::env::temp_dir().join(format!("qm_layers_{}.lua", std::process::id()));
        std::fs::write(&path, &text).unwrap();
        let check = format!(
            "local f, e = loadfile([[{}]]) if not f then print(e) os.exit(1) end print('ok')",
            path.display()
        );
        let out = std::process::Command::new(lua)
            .arg("-e")
            .arg(&check)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
