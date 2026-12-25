//! Faction mods: turns checked `faction.toml` files into patches for the game.
//!
//! Three patches come out when at least one faction is active:
//! - `qm_factions_expected` (top of `main.lua`): which faction each side expects, so the save
//!   cleanup in the loader runtime knows what to keep;
//! - `qm_factions` (in `love.load`, after assets and the save have loaded): the runtime from
//!   `faction_runtime.lua` plus the compiled faction data;
//! - `qm_factions_vehicle_label` (`urb_engine.lua`): shows a reskinned vehicle's name in its
//!   tooltip instead of its tag.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

use std::fs;
use std::path::{Path, PathBuf};

use log::*;
use qm_schema::faction::{self, FactionReport, ResolvedFaction, Side, FACTION_FILE};
use qm_schema::DiagnosticSeverity;
use zip::ZipArchive;

use crate::handshake::LoadOrderPlan;
use crate::patch::loader::{self, ZIP_UNPACK_MAX};
use crate::patch::{
    InsertPosition, OnFailurePolicy, Patch, PatternPatch, Priority, RegexPatch, Target,
};

/// The game-side runtime, shipped inside QuarterMaster.
pub const FACTION_RUNTIME: &str = include_str!("faction_runtime.lua");

/// Runs after every mod patch at the same anchors.
pub const FACTION_PATCH_PRIORITY: Priority = i32::MAX / 2;

/// A faction that passed its checks, ready to compile.
#[derive(Debug, Clone)]
pub struct LoadedFaction {
    pub mod_id: String,
    pub priority: Priority,
    /// Folder holding `faction.toml` and the files it names.
    pub root: PathBuf,
    pub faction: ResolvedFaction,
}

/// Logs a report's diagnostics against a mod.
pub fn log_report(mod_id: &str, report: &FactionReport) {
    for d in &report.diagnostics {
        match d.severity {
            DiagnosticSeverity::Error => error!("[Faction] {mod_id}: {}", d.message),
            DiagnosticSeverity::Warning => warn!("[Faction] {mod_id}: {}", d.message),
            DiagnosticSeverity::Info => info!("[Faction] {mod_id}: {}", d.message),
        }
    }
    if report.has_errors() {
        error!("[Faction] {mod_id}: faction not loaded because of the errors above.");
    }
}

/// For a zip mod with a `faction.toml`, unpacks the folder that holds it next to the zip
/// (`<Mods>/qm/zip_factions/<zip name>/`) so the runtime can read its files.
pub fn extract_zip_faction(zip_file: &Path) -> Option<PathBuf> {
    let file = fs::File::open(zip_file).ok()?;
    let mut zip = ZipArchive::new(file).ok()?;
    let names: Vec<String> = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().map(|f| f.name().replace('\\', "/")))
        .collect();
    let prefix = names
        .iter()
        .filter(|n| n.rsplit('/').next() == Some(FACTION_FILE))
        .map(|n| n[..n.len() - FACTION_FILE.len()].to_string())
        .min_by_key(|p| p.len())?;
    let out = zip_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("qm")
        .join("zip_factions")
        .join(loader::zip_folder_name(zip_file));
    let _ = fs::remove_dir_all(&out);
    let mut budget = ZIP_UNPACK_MAX;
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else {
            continue;
        };
        let name = entry.name().replace('\\', "/");
        if name.ends_with('/') || !name.starts_with(&prefix) {
            continue;
        }
        let Some(rel) = entry.enclosed_name().and_then(|p| {
            let p = p.to_string_lossy().replace('\\', "/");
            p.strip_prefix(&prefix).map(|s| s.to_string())
        }) else {
            continue;
        };
        // A file that fails here would only show up later as "missing file" in the game log.
        if let Err(e) = loader::unpack_entry(entry, &out.join(&rel), None, &mut budget) {
            warn!(
                "[Faction] could not unpack {} from {}: {e}",
                rel,
                zip_file.display()
            );
        }
    }
    Some(out)
}

/// Writes a JSON value as a Lua literal. Strings never contain raw newlines, so the result
/// survives being re-indented by a pattern patch.
pub fn to_lua(v: &serde_json::Value, out: &mut String) {
    use serde_json::Value;
    match v {
        Value::Null => out.push_str("nil"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else {
                let f = n.as_f64().unwrap_or(0.0);
                if f.is_finite() {
                    out.push_str(&format!("{f:?}"));
                } else {
                    out.push('0');
                }
            }
        }
        Value::String(s) => lua_string(s, out),
        Value::Array(items) => {
            out.push('{');
            for item in items {
                to_lua(item, out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Object(map) => {
            out.push('{');
            for (k, item) in map {
                if item.is_null() {
                    continue;
                }
                out.push('[');
                lua_string(k, out);
                out.push_str("]=");
                to_lua(item, out);
                out.push(',');
            }
            out.push('}');
        }
    }
}

fn lua_string(s: &str, out: &mut String) {
    out.push_str(&lua_quote(s));
}

/// A Lua string literal. Control characters are escaped; UTF-8 text passes through.
pub(crate) fn lua_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || c as u32 == 127 => out.push_str(&format!("\\{:03}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(crate) fn lua_path(p: &Path) -> String {
    dunce::simplified(p).to_string_lossy().replace('\\', "/")
}

/// How the plan's `asset_exclusions` names a faction.
pub fn faction_source(id: &str) -> String {
    format!("faction:{id}")
}

/// The compiled data table for the runtime. With a plan, each faction also gets `excluded`:
/// the globals (and `folder/stem` voice files) a choice gave to another source (D78).
pub fn faction_data_lua(active: &[LoadedFaction], plan: Option<&LoadOrderPlan>) -> String {
    faction_data_lua_with(active, plan, &std::collections::BTreeMap::new())
}

/// `faction_data_lua`, with what compat mods' asset choices leave out as well (`more`:
/// source -> names).
pub fn faction_data_lua_with(
    active: &[LoadedFaction],
    plan: Option<&LoadOrderPlan>,
    more: &std::collections::BTreeMap<String, Vec<String>>,
) -> String {
    let mut list = Vec::new();
    for lf in active {
        let mut v = serde_json::to_value(&lf.faction).unwrap_or_default();
        if let Some(obj) = v.as_object_mut() {
            obj.insert("root".into(), lua_path(&lf.root).into());
            obj.insert("mod_id".into(), lf.mod_id.clone().into());
            let source = faction_source(&lf.faction.id);
            let mut excluded: std::collections::BTreeSet<&String> = plan
                .map_or(&[][..], |p| p.asset_exclusions_of(&source))
                .iter()
                .collect();
            excluded.extend(more.get(&source).into_iter().flatten());
            if !excluded.is_empty() {
                let set: serde_json::Map<String, serde_json::Value> = excluded
                    .iter()
                    .map(|k| ((*k).clone(), true.into()))
                    .collect();
                obj.insert("excluded".into(), set.into());
            }
        }
        list.push(v);
    }
    let mut out = String::new();
    to_lua(&serde_json::json!({ "factions": list }), &mut out);
    out
}

fn pattern_patch(
    id: &str,
    name: &str,
    target: &str,
    pattern: &str,
    position: InsertPosition,
    payload: String,
) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: pattern.to_string(),
        position,
        target: Target::Single(target.to_string()),
        payload,
        match_indent: false,
        times: Some(1),
        overwrite: false,
        id: Some(id.to_string()),
        name: Some(name.to_string()),
        description: None,
        requires: Vec::new(),
        priority: Some(FACTION_PATCH_PRIORITY),
        before: Vec::new(),
        after: Vec::new(),
        on_failure: OnFailurePolicy::Warn,
        anchors: Vec::new(),
        sites: Vec::new(),
        stack: None,
        apply_as: None,
        mod_id: Some("quartermaster".to_string()),
        disabled: false,
        qm: Default::default(),
    })
}

/// The patches for the active factions (at most one per side). Empty when there are none.
/// `plan` gives what each faction leaves out (`asset_exclusions`).
pub fn build_faction_patches(active: &[LoadedFaction], plan: Option<&LoadOrderPlan>) -> Vec<Patch> {
    build_faction_patches_with(active, plan, &std::collections::BTreeMap::new())
}

/// `build_faction_patches`, with what compat mods' asset choices leave out as well.
pub fn build_faction_patches_with(
    active: &[LoadedFaction],
    plan: Option<&LoadOrderPlan>,
    more: &std::collections::BTreeMap<String, Vec<String>>,
) -> Vec<Patch> {
    if active.is_empty() {
        return Vec::new();
    }

    let mut expected = String::from("_G.__qm_factions_expected = {");
    let mut weapons = String::from("_G.__qm_factions_expected_weapons = {");
    for lf in active {
        expected.push_str(&format!(
            "[{}]={},",
            lua_quote(lf.faction.replaces.as_str()),
            lua_quote(&lf.faction.side_id)
        ));
        for w in lf.faction.weapons.iter().filter(|w| w.mode == "new") {
            weapons.push_str(&format!("[{}]=true,", lua_quote(&w.tag)));
        }
    }
    expected.push('}');
    weapons.push('}');

    let names: Vec<String> = active
        .iter()
        .map(|lf| format!("{} ({})", lf.faction.name, lf.faction.replaces.label()))
        .collect();
    let mut main_payload = format!(
        "-- QuarterMaster factions: {}\nif not _G.__qm_factions_runtime then\n(function()\n{}\nend)()\nend\n",
        names.join(", "),
        FACTION_RUNTIME
    );
    // The data sits in its own function so its strings don't count against love.load's
    // constant limit.
    main_payload.push_str("_G.__qm_factions_apply((function() return ");
    main_payload.push_str(&faction_data_lua_with(active, plan, more));
    main_payload.push_str(" end)())\n");

    let mut patches = vec![
        pattern_patch(
            "qm_factions_expected",
            "Faction save check",
            "main.lua",
            "require \"includes/ai\"",
            InsertPosition::Before,
            format!("{expected}\n{weapons}\n"),
        ),
        pattern_patch(
            "qm_factions",
            &format!("Factions: {}", names.join(", ")),
            "main.lua",
            "tensionLoop:setLooping(true)",
            InsertPosition::Before,
            main_payload,
        ),
    ];

    if active.iter().any(|lf| {
        lf.faction.vehicles.iter().any(|v| v.name.is_some())
            || lf.faction.vehicle_variants.iter().any(|v| v.name.is_some())
    }) {
        patches.push(regex_patch(
            "qm_factions_vehicle_label",
            "Faction vehicle names",
            "includes/urb_engine.lua",
            r#"player\.deployedVehicles\[id\]\.tag\.\."\|""#,
            r#"(__qm_vehicle_label and __qm_vehicle_label(player.deployedVehicles[id]) or player.deployedVehicles[id].tag).."|""#,
        ));
    }

    // The Sarge's title ([ranks] sarge). The game names him "Sarge" when he comes, finds him
    // by that name, and says the word in a few lines; all of these read the runtime's
    // __qm_sarge_text and __qm_is_sarge, which also know a Sarge from a save made before.
    if active
        .iter()
        .any(|lf| lf.faction.ranks.as_ref().is_some_and(|r| r.sarge.is_some()))
    {
        let named = r#"(__qm_sarge_text and __qm_sarge_text("Sarge") or "Sarge")"#;
        patches.push(regex_patch(
            "qm_factions_sarge_name",
            "Faction Sarge: his name",
            "includes/urb_engine.lua",
            r#"\.name = "Sarge""#,
            &format!(".name = {named}"),
        ));
        patches.push(regex_patch(
            "qm_factions_sarge_name_mnb2",
            "Faction Sarge: his name (called in)",
            "includes/mnb2.lua",
            r#"\.name = "Sarge""#,
            &format!(".name = {named}"),
        ));
        patches.push(with_times(
            regex_patch(
                "qm_factions_sarge_found",
                "Faction Sarge: finding him",
                "includes/urb_engine.lua",
                r#"([A-Za-z_][\w.\[\]]*)\.name == "Sarge""#,
                r#"(__qm_is_sarge and __qm_is_sarge(${1}) or ${1}.name == "Sarge")"#,
            ),
            2,
        ));
        let line = r#"(__qm_sarge_text and __qm_sarge_text("${1}") or "${1}")"#;
        patches.push(with_times(
            regex_patch(
                "qm_factions_sarge_lines",
                "Faction Sarge: lines about him",
                "includes/urb_engine.lua",
                r#""(Sarge Babysit \+1xp|unpinned by Sarge!!|There's only one Sarge, me\.|There is only one Sarge\. \\nAnd he died on your watch!!|HEADS UP, SARGE IN THE AO!!)""#,
                line,
            ),
            5,
        ));
        patches.push(regex_patch(
            "qm_factions_sarge_lines_mnb2",
            "Faction Sarge: lines about him (called in)",
            "includes/mnb2.lua",
            r#""(There's only one Sarge\.\.)""#,
            line,
        ));
    }

    // [intro]: the landing's date and unit (its briefing cards), and lines under the opening logo.
    let intros: Vec<_> = active
        .iter()
        .filter_map(|lf| lf.faction.intro.as_ref())
        .collect();
    if intros.iter().any(|i| i.date.is_some()) {
        patches.push(regex_patch(
            "qm_factions_intro_date",
            "Faction intro: the date",
            "includes/landingSequence.lua",
            r#"'June 6, 1944'"#,
            r#"(__qm_intro_date or 'June 6, 1944')"#,
        ));
    }
    if intros.iter().any(|i| i.unit.is_some()) {
        patches.push(regex_patch(
            "qm_factions_intro_unit",
            "Faction intro: the unit",
            "includes/landingSequence.lua",
            r#"'Company C, 116th Regiment, 29th Division'"#,
            r#"(__qm_intro_unit or 'Company C, 116th Regiment, 29th Division')"#,
        ));
    }
    if intros.iter().any(|i| !i.lines.is_empty()) {
        patches.push(pattern_patch(
            "qm_factions_intro_lines",
            "Faction intro: lines under the opening logo",
            "includes/menuIntro.lua",
            "g.draw(logo,640,360,0,scale,scale,360,302)",
            InsertPosition::After,
            INTRO_LINES_PAYLOAD.to_string(),
        ));
    }

    // [ranks] promotion_skill: the skill a promotion gives, read from __qm_promotion_skill.
    // The rank line is part of the pattern, so class bonuses elsewhere are left alone.
    if active.iter().any(|lf| {
        lf.faction
            .ranks
            .as_ref()
            .is_some_and(|r| !r.promotion_skill.is_empty())
    }) {
        patches.push(with_times(
            regex_patch(
                "qm_factions_promotion_skill",
                "Faction promotions: skill gained",
                "includes/urb_engine.lua",
                r#"(\.rank == ([123])\) then\s+player\.deployedTroops\[convertedId\(specID\)\]\.skill = player\.deployedTroops\[convertedId\(specID\)\]\.skill \+ )(5|10|15)\b"#,
                "${1}(__qm_promotion_skill and __qm_promotion_skill[${2}] or ${3})",
            ),
            3,
        ));
    }

    // The game drops a magazine on reload only for its own magazine names; any other name
    // leaves an empty particle that crashes the particle update. The runtime lists a faction's
    // own magazine sprites in __qm_mag_sprites, and this makes them drop like the generic one.
    let own_magazine = active.iter().any(|lf| {
        lf.faction.weapons.iter().any(|w| {
            w.mag_file.is_some()
                || w.mag_name
                    .as_deref()
                    .is_some_and(|m| !faction::vanilla::is_magazine(m))
        })
    });
    if own_magazine {
        patches.push(magazine_patch());
    }

    // Standardization turns every Springfield still in hand into an M1 after it has asked
    // nonStandard: not one the faction's [standard_issue] calls standard.
    if active
        .iter()
        .any(|lf| lf.faction.replaces == Side::Allied && lf.faction.standard_issue.is_some())
    {
        patches.push(with_times(
            regex_patch(
                "qm_factions_keeps_springfield",
                "Faction standard issue: the Springfield",
                "includes/bcChecks.lua",
                r#"if\((player\.deployedTroops\[i\])\.weapon\.tag == "springfield"\) then"#,
                r#"if(${1}.weapon.tag == "springfield" and not (__qm_keeps_springfield and __qm_keeps_springfield(${1}))) then"#,
            ),
            1,
        ));
    }

    // The game picks the firing sound of the Garand and Springfield families by tag, not by
    // weapon.sound. When a faction reskins one of them with its own sound, check first.
    let tag_sound_reskin = active.iter().any(|lf| {
        lf.faction.weapons.iter().any(|w| {
            w.mode == "reskin"
                && (w.sound_name.is_some() || !w.sounds.is_empty())
                && faction::vanilla::TAG_PICKED_SOUNDS.contains(&w.tag.as_str())
        })
    });
    if tag_sound_reskin {
        patches.extend(tag_sound_patches());
    }
    patches
}

/// What `[[weapons]]` in a mod's `qm.toml` need besides `QM.Weapons`: a magazine of its own that
/// drops, and a sound of its own for a gun whose sound the game picks by tag.
pub fn build_weapon_table_patches(mods: &[crate::patch::plan::ModMeta]) -> Vec<Patch> {
    if !mods
        .iter()
        .any(|m| m.features.contains(faction::vanilla::WEAPON_TABLES_FEATURE))
    {
        return Vec::new();
    }
    std::iter::once(magazine_patch())
        .chain(tag_sound_patches())
        .collect()
}

fn magazine_patch() -> Patch {
    pattern_patch(
        "qm_factions_magazines",
        "Faction magazine sprites",
        "includes/particlesSystem.lua",
        "function addParticle(particle, typez, x, y, rotationz)",
        InsertPosition::After,
        MAGAZINE_PAYLOAD.to_string(),
    )
}

fn tag_sound_patches() -> Vec<Patch> {
    [
        ("qm_factions_tag_sound_player", "includes/urb_engine.lua"),
        ("qm_factions_tag_sound_ai", "includes/ai.lua"),
    ]
    .into_iter()
    .map(|(id, target)| {
        regex_patch(
                id,
                "Faction weapon sounds",
                target,
                r#"(?m)^(?P<indent>[ \t]*)if\(player\.deployedTroops\[idz\]\.weapon\.tag == "m1""#,
                "${indent}if(__qm_sound_by_tag and __qm_sound_by_tag[player.deployedTroops[idz].weapon.tag]) then\n${indent}  clone_sfx = _G[player.deployedTroops[idz].weapon.sound]:clone()\n${indent}elseif(player.deployedTroops[idz].weapon.tag == \"m1\"",
            )
    })
    .collect()
}

/// A regex patch that must match `n` times.
fn with_times(mut p: Patch, n: usize) -> Patch {
    if let Patch::Regex(r) = &mut p {
        r.times = Some(n);
    }
    p
}

/// Goes after the first screen's "URB and the MNB community presents".
/// Under the logo (which ends near y 537), fading with it; the logo's CRT shader is left off
/// for the text. `g` and `level` are menuIntro.lua's own.
const INTRO_LINES_PAYLOAD: &str = r#"    if __qm_intro_lines then
      g.setShader()
      if rawget(_G, "bigFont") then g.setFont(bigFont) end
      g.setColor(190 / 255, 190 / 255, 190 / 255, level())
      for __qm_i, __qm_line in ipairs(__qm_intro_lines) do
        g.printf(__qm_line, 0, 525 + 35 * __qm_i, 1280, "center")
      end
    end
"#;

/// Goes at the top of the game's `addParticle`.
const MAGAZINE_PAYLOAD: &str = r#"  if __qm_mag_sprites and __qm_mag_sprites[typez] then
    local __qm_mag = _G[typez]
    addParticle(particle, "genericMag", x, y, rotationz)
    if __qm_mag ~= nil then
      particle.typez = typez
      particle.sprite = typez
      particle.xoffset = __qm_mag:getWidth()/2
      particle.yoffset = __qm_mag:getHeight()/2
    end
    return
  end
"#;

/// A regex patch QuarterMaster owns that must match `times` times.
pub(crate) fn regex_patch_times(
    id: &str,
    name: &str,
    target: &str,
    pattern: &str,
    payload: &str,
    times: usize,
) -> Patch {
    with_times(regex_patch(id, name, target, pattern, payload), times)
}

fn regex_patch(id: &str, name: &str, target: &str, pattern: &str, payload: &str) -> Patch {
    Patch::Regex(RegexPatch {
        group: None,
        target: Target::Single(target.to_string()),
        pattern: pattern.to_string(),
        position: InsertPosition::At,
        root_capture: None,
        payload: payload.to_string(),
        line_prepend: String::new(),
        times: Some(1),
        verbose: false,
        id: Some(id.to_string()),
        name: Some(name.to_string()),
        description: None,
        requires: Vec::new(),
        priority: Some(FACTION_PATCH_PRIORITY),
        before: Vec::new(),
        after: Vec::new(),
        on_failure: OnFailurePolicy::Warn,
        anchors: Vec::new(),
        sites: Vec::new(),
        stack: None,
        mod_id: Some("quartermaster".to_string()),
        disabled: false,
        qm: Default::default(),
    })
}

/// Checks a mod's faction (if any) and returns it when it loads cleanly: one entry per side
/// it holds (the side it `replaces`, then its `[allied]` or `[axis]` half). Logs everything.
pub fn load_mod_faction(mod_id: &str, priority: Priority, root: &Path) -> Vec<LoadedFaction> {
    load_mod_faction_noted(mod_id, priority, root, &mut Vec::new())
}

/// `load_mod_faction`, with its errors and warnings also added to `notes` as
/// `<mod id>: faction.toml: <message>` (and the refusal when it has errors), for the patch
/// report the launcher reads.
pub fn load_mod_faction_noted(
    mod_id: &str,
    priority: Priority,
    root: &Path,
    notes: &mut Vec<String>,
) -> Vec<LoadedFaction> {
    if !faction::has_faction_file(root) {
        return Vec::new();
    }
    let report = faction::load_faction(root);
    log_report(mod_id, &report);
    if report.has_errors() {
        notes.push(format!(
            "{mod_id}: faction.toml was not loaded because of errors; the game runs without this faction"
        ));
    }
    for d in report
        .diagnostics
        .iter()
        .filter(|d| !matches!(d.severity, DiagnosticSeverity::Info))
        .take(50)
    {
        let msg = d.message.trim_start_matches("faction.toml: ");
        notes.push(format!("{mod_id}: faction.toml: {msg}"));
    }
    let FactionReport { faction, other, .. } = report;
    faction
        .into_iter()
        .chain(other)
        .map(|faction| LoadedFaction {
            mod_id: mod_id.to_string(),
            priority,
            root: root.to_path_buf(),
            faction,
        })
        .collect()
}

/// A mod with both halves active keeps what they share (weapons, ordnance, images, text, hooks
/// ...) on one of them, the Allied one, so nothing is registered, patched or hooked twice. A
/// mod with one half active keeps it all on that half.
pub fn share_once(active: &mut [LoadedFaction]) {
    let with_allied: std::collections::BTreeSet<String> = active
        .iter()
        .filter(|lf| lf.faction.replaces == Side::Allied)
        .map(|lf| lf.mod_id.clone())
        .collect();
    for lf in active.iter_mut() {
        if lf.faction.replaces != Side::Axis || !with_allied.contains(&lf.mod_id) {
            continue;
        }
        let f = &mut lf.faction;
        f.weapons.clear();
        f.pools.clear();
        f.text.clear();
        f.strings.clear();
        f.buffs.clear();
        f.perks.clear();
        f.abilities.clear();
        f.conditions.clear();
        f.sprites.clear();
        f.sprite_sizes.clear();
        f.sprite_variants.clear();
        f.sounds.clear();
        f.sound_lines.clear();
        f.explosions.clear();
        f.ordnance.clear();
        f.grenade_reskins.clear();
        f.civilians.clear();
        f.hooks = None;
    }
}

/// The game's weapon pools that arm each side: the Allied ones the player's soldiers (recruits,
/// reinforcements, loot, trench abilities), the Axis ones the Germans.
const ALLIED_POOLS: &[&str] = &[
    "allied",
    "allied_sniper",
    "grunt",
    "para",
    "resistance",
    "smg",
];
const AXIS_POOLS: &[&str] = &["axis", "axis_crew"];

/// A file with both sides whose other side lost the pick to another mod: the half that runs
/// leaves out the shared edits that are that side's, its pools and (for the Allies, whose
/// classes have the skills) its ordnance's class skills, so they don't reach the other mod's
/// faction. Returns a line per half trimmed.
fn leave_out_other_side(
    active: &mut [LoadedFaction],
    two_sided: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    let running: std::collections::BTreeSet<(String, Side)> = active
        .iter()
        .map(|lf| (lf.mod_id.clone(), lf.faction.replaces))
        .collect();
    let mut told = Vec::new();
    for lf in active.iter_mut() {
        let other = lf.faction.replaces.other();
        if !two_sided.contains(&lf.mod_id) || running.contains(&(lf.mod_id.clone(), other)) {
            continue;
        }
        let f = &mut lf.faction;
        let pools = if other == Side::Allied {
            ALLIED_POOLS
        } else {
            AXIS_POOLS
        };
        let mut gone: Vec<String> = Vec::new();
        f.pools.retain(|name, _| {
            let keep = !pools.contains(&name.as_str());
            if !keep {
                gone.push(format!("[pools.{name}]"));
            }
            keep
        });
        // Voice lines the other side's soldiers speak.
        f.sound_lines.retain(|id, line| {
            let before = line.replaces.len();
            line.replaces
                .retain(|n| qm_schema::faction::vanilla::sound_side(n) != Some(other));
            if line.replaces.len() < before {
                gone.push(format!(
                    "[sound_lines.{id}]'s voices of the {}",
                    other.label()
                ));
            }
            !line.replaces.is_empty()
        });
        if other == Side::Allied {
            for g in &mut f.ordnance {
                if g.skill_class.is_some() {
                    gone.push(format!("{}'s class skill", g.id));
                    g.skill_class = None;
                    g.skill_slot = None;
                }
            }
        }
        if !gone.is_empty() {
            told.push(format!(
                "Faction mod '{}': its side for the {} is not picked, so its edits for the {} are left out: {}.",
                lf.mod_id,
                other.label(),
                other.label(),
                gone.join(", ")
            ));
        }
    }
    told
}

/// One faction per side, and why each other one is left out. Logs nothing (previews, D73).
pub fn pick_active_quiet(candidates: Vec<LoadedFaction>) -> (Vec<LoadedFaction>, Vec<String>) {
    let picked = pick_active_for(candidates, None);
    (picked.active, picked.skipped)
}

/// The factions that run, one per side.
#[derive(Debug, Clone, Default)]
pub struct FactionPick {
    pub active: Vec<LoadedFaction>,
    /// Why each other faction is left out.
    pub skipped: Vec<String>,
    /// A pick that could not be honoured; the mod priority decided instead.
    pub notes: Vec<String>,
    /// A side's shared edits left out because that side of the file lost the pick.
    pub trimmed: Vec<String>,
}

/// One faction per side. A side the plan picks a faction for (`factions`, D82) gets that
/// faction whatever the priorities are; a pick that names no loaded faction of that side is
/// noted and the highest priority wins, as it does without a pick. Logs nothing.
pub fn pick_active_for(
    candidates: Vec<LoadedFaction>,
    plan: Option<&LoadOrderPlan>,
) -> FactionPick {
    let mut out = FactionPick::default();
    let two_sided: std::collections::BTreeSet<String> = candidates
        .iter()
        .filter(|a| a.faction.replaces == Side::Allied)
        .filter(|a| {
            candidates
                .iter()
                .any(|b| b.mod_id == a.mod_id && b.faction.replaces == Side::Axis)
        })
        .map(|a| a.mod_id.clone())
        .collect();
    let mut pool = candidates;
    for side in [Side::Allied, Side::Axis] {
        let Some(want) = plan.and_then(|p| p.faction_pick(side.as_str())) else {
            continue;
        };
        let is_pick =
            |lf: &LoadedFaction| lf.faction.replaces == side && lf.faction.side_id == want;
        let Some(winner) = pool
            .iter()
            .find(|lf| is_pick(lf))
            .map(|lf| lf.mod_id.clone())
        else {
            if pool.iter().any(|lf| lf.faction.replaces == side) {
                out.notes.push(format!(
                    "The faction picked for the {} ('{want}') is not enabled or did not load; the mod priority decides instead.",
                    side.label()
                ));
            }
            continue;
        };
        pool.retain(|lf| {
            let keep = lf.faction.replaces != side || lf.mod_id == winner;
            if !keep {
                out.skipped.push(format!(
                    "Faction mod '{}' also replaces the {}; '{winner}' is picked for this profile.",
                    lf.mod_id,
                    side.label()
                ));
            }
            keep
        });
    }
    let keyed: Vec<(i32, String, Side, LoadedFaction)> = pool
        .into_iter()
        .map(|lf| (lf.priority, lf.mod_id.clone(), lf.faction.replaces, lf))
        .collect();
    let (active, skipped) = faction::pick_active(&keyed);
    out.active = active.into_iter().map(|(_, lf)| lf).collect();
    share_once(&mut out.active);
    out.trimmed = leave_out_other_side(&mut out.active, &two_sided);
    out.skipped.extend(skipped);
    out
}

/// One faction per side (the plan's pick, else the highest priority); logs the ones left
/// out. Returns the active factions and the picks that could not be honoured.
pub fn choose_active(
    candidates: Vec<LoadedFaction>,
    plan: Option<&LoadOrderPlan>,
) -> (Vec<LoadedFaction>, Vec<String>) {
    let FactionPick {
        active,
        skipped,
        notes,
        trimmed,
    } = pick_active_for(candidates, plan);
    for msg in skipped.iter().chain(&notes) {
        warn!("[Faction] {msg}");
    }
    for msg in &trimmed {
        info!("[Faction] {msg}");
    }
    for lf in &active {
        info!(
            "[Faction] {} ({}) replaces the {}.",
            lf.faction.name,
            lf.mod_id,
            lf.faction.replaces.label()
        );
    }
    (active, notes)
}

#[cfg(test)]
#[path = "faction_tests.rs"]
mod tests;
