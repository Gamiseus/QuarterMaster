//! Built-in menu framework: synthesizes patches for QM.Menu and compiles mod configuration.

use qm_schema::ModConfigSchema;

use crate::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Priority, Target};

pub const MENU_RUNTIME: &str = include_str!("menu_runtime.lua");
pub const INPUT_RUNTIME: &str = include_str!("input_runtime.lua");
/// QuarterMaster's page in the game's menus; part of `QM_RUNTIME_FOOTER_PAYLOAD`.
pub const QM_PAGE_RUNTIME: &str = include_str!("qm_page_runtime.lua");
pub const MENU_PATCH_PRIORITY: Priority = i32::MAX / 2 + 10;

#[derive(Debug, Clone)]
pub struct LoadedModConfig {
    pub mod_id: String,
    pub priority: Priority,
    pub config: ModConfigSchema,
}

/// Compiles loaded mod configurations into a Lua table literal string for the game runtime.
pub fn compile_menu_configs(configs: &[LoadedModConfig]) -> String {
    let mut map = serde_json::Map::new();
    for cfg in configs {
        let mut val = serde_json::to_value(&cfg.config).unwrap_or_default();
        if let Some(obj) = val.as_object_mut() {
            obj.insert("priority".into(), serde_json::json!(cfg.priority));
        }
        map.insert(cfg.mod_id.clone(), val);
    }
    let mut out = String::new();
    crate::patch::faction::to_lua(&serde_json::Value::Object(map), &mut out);
    out
}

pub(crate) fn pattern_patch(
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
        match_indent: true,
        times: Some(1),
        overwrite: false,
        id: Some(id.to_string()),
        name: Some(name.to_string()),
        description: None,
        requires: Vec::new(),
        priority: Some(MENU_PATCH_PRIORITY),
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

/// One mod for QuarterMaster's About tab: its id, name and version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutMod {
    pub id: String,
    pub name: String,
    pub version: String,
}

/// What QuarterMaster's About tab shows: its version and the mods loaded, in load order. Lua
/// source, which the page reads as `qm.about`.
pub fn about_lua(mods: &[AboutMod]) -> String {
    use crate::patch::faction::lua_quote;
    let list: Vec<String> = mods
        .iter()
        .map(|m| {
            format!(
                "{{id={},name={},version={}}}",
                lua_quote(&m.id),
                lua_quote(&m.name),
                lua_quote(&m.version)
            )
        })
        .collect();
    format!(
        "return {{version={},mods={{{}}}}}",
        lua_quote(crate::QM_VERSION),
        list.join(",")
    )
}

/// The patches that inject QM.Menu and QM.Input with the mods' options, cards, pages, keybinds
/// and own screens, when a loaded mod has a config. QuarterMaster's page in the game's menus,
/// which shows them, is in the code QuarterMaster adds to main.lua (`QM_RUNTIME_FOOTER_PAYLOAD`).
pub fn build_menu_patches(
    configs: &[LoadedModConfig],
    mods: &[crate::patch::plan::ModMeta],
) -> Vec<Patch> {
    // The keys of QM.Hud's buttons are keybinds too.
    let hud = qm_schema::faction::vanilla::HUD_FEATURE;
    if configs.is_empty() && !mods.iter().any(|m| m.features.contains(hud)) {
        return Vec::new();
    }
    let compiled_lua = compile_menu_configs(configs);

    let runtime_payload = format!(
        "if not _G.QM then _G.QM = {{}} end\nif not _G.QM.Menu then\n(function()\n{}\nend)()\nend\nif not _G.QM.Input then\n(function()\n{}\nend)()\nend\n",
        MENU_RUNTIME,
        INPUT_RUNTIME
    );

    let init_payload = format!(
        "if QM and QM.Menu and QM.Menu.applyConfigs then\n  QM.Menu.applyConfigs((function() return {} end)())\nend\nif QM and QM.Input and QM.Input.applyConfigs then\n  QM.Input.applyConfigs((function() return {} end)())\nend\n",
        compiled_lua,
        compiled_lua
    );

    // The buttons of a mod's own screen (QM.Menu.allocatePage), where the game adds a menu
    // page's buttons.
    let urb_screens_pattern = r#"  elseif(menuPage == 10) then 
    buttons[#buttons+1] = Button.new(32, 686, 60, 30, "menu_back","active", true, mouseOverBack)"#;

    let urb_screens_payload = r#"  elseif QM and QM.Menu and QM.Menu.customPages and QM.Menu.customPages[menuPage] then
    if QM.Menu.customPages[menuPage].registerButtons then QM.Menu.customPages[menuPage].registerButtons() end"#;

    // Three lines: the first two alone are also in other functions, and this patch is for
    // `newProfile` only.
    let urb_new_profile_pattern =
        "player.learningDays = 0\n  player.broomTimer = 0\n  player.germCommanderTP = 0";
    let urb_new_profile_payload = "if QM and QM.syncToPlayer then QM.syncToPlayer(player) end";

    let urb_update_profile_pattern = r#"print("check for profile updates..")"#;
    let urb_update_profile_payload = "if QM and QM.syncToPlayer then QM.syncToPlayer(player) end";

    let main_battle_sync_pattern = "mnb3Tomnb2_maxWave = player.maxWave";
    let main_battle_sync_payload = "if QM and QM.syncBattleGlobals then QM.syncBattleGlobals() end";

    vec![
        pattern_patch(
            "qm_menu_runtime",
            "QuarterMaster Menu Runtime",
            "main.lua",
            r#"require "includes/directives""#,
            InsertPosition::After,
            runtime_payload,
        ),
        pattern_patch(
            "qm_menu_init",
            "QuarterMaster Menu Init & Settings",
            "main.lua",
            "tensionLoop:setLooping(true)",
            InsertPosition::Before,
            init_payload,
        ),
        pattern_patch(
            "qm_settings_battle_sync",
            "QuarterMaster Settings Battle Transition Sync",
            "main.lua",
            main_battle_sync_pattern,
            InsertPosition::After,
            main_battle_sync_payload.to_string(),
        ),
        pattern_patch(
            "qm_menu_urb_screens",
            "QuarterMaster: the buttons of a mod's own screen",
            "includes/urb_engine.lua",
            urb_screens_pattern,
            InsertPosition::After,
            urb_screens_payload.to_string(),
        ),
        pattern_patch(
            "qm_settings_profile_new",
            "QuarterMaster Settings Default Seeding",
            "includes/urb_engine.lua",
            urb_new_profile_pattern,
            InsertPosition::After,
            urb_new_profile_payload.to_string(),
        ),
        pattern_patch(
            "qm_settings_profile_update",
            "QuarterMaster Settings Profile Update Sync",
            // The game's upgrade of an older profile, run as each is read (`player` is the
            // profile there).
            "includes/profileMigrations.lua",
            urb_update_profile_pattern,
            InsertPosition::After,
            urb_update_profile_payload.to_string(),
        ),
        pattern_patch(
            "qm_input_hooks",
            "QuarterMaster Input Shim Hooks",
            "main.lua",
            "function love.textinput(t)",
            InsertPosition::Before,
            "if QM and QM.Input and QM.Input.installHooks then QM.Input.installHooks() end\n\n"
                .to_string(),
        ),
    ]
}
