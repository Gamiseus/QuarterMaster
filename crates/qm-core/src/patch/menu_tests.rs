use super::*;
use qm_schema::{ConfigOptionDef, ConfigOptionType, ConfigValue, ModConfigSchema};

#[test]
fn test_compile_menu_configs_generates_valid_lua_table() {
    let schema = ModConfigSchema {
        mod_id: Some("tactical_overhaul".into()),
        name: "Tactical Overhaul".into(),
        options: vec![ConfigOptionDef {
            id: "smart_move".into(),
            label: "Smart Move".into(),
            option_type: ConfigOptionType::Checkbox,
            default: Some(ConfigValue::Bool(true)),
            description: Some("Cover distribution".into()),
            options: Vec::new(),
            labels: Vec::new(),
            min: None,
            max: None,
            step: None,
            show_if: None,
            button_text: None,
            aliases: Vec::new(),
            on_click: None,
            submenu: None,
            locked: false,
            locked_if: None,
            max_length: None,
            placeholder: None,
        }],
        modes: Vec::new(),
        pages: Vec::new(),
        keybinds: Vec::new(),
    };

    let loaded = LoadedModConfig {
        mod_id: "tactical_overhaul".into(),
        priority: 50,
        config: schema,
    };

    let lua = compile_menu_configs(&[loaded]);
    assert!(
        lua.starts_with('{'),
        "Compiled config must be a Lua table literal"
    );
    assert!(
        lua.contains(r#"["tactical_overhaul"]"#),
        "Must contain mod_id key"
    );
    assert!(
        lua.contains(r#"["id"]="smart_move""#),
        "Must contain option id"
    );
    assert!(
        lua.contains(r#"["default"]=true"#),
        "Must contain default value"
    );
}

#[test]
fn test_build_menu_patches_generates_synthetic_patches() {
    // Without a mod config there is nothing to inject: QuarterMaster's page is in the footer.
    assert!(build_menu_patches(&[], &[]).is_empty());

    let loaded = LoadedModConfig {
        mod_id: "test_mod".into(),
        priority: 50,
        config: ModConfigSchema {
            mod_id: Some("test_mod".into()),
            name: "Test Mod".into(),
            options: Vec::new(),
            modes: Vec::new(),
            pages: Vec::new(),
            keybinds: Vec::new(),
        },
    };
    let about = [AboutMod {
        id: "test_mod".into(),
        name: "Test \"Mod\"".into(),
        version: "1.0.0".into(),
    }];
    let patches = build_menu_patches(&[loaded], &about);
    let ids: Vec<&str> = patches.iter().filter_map(|p| p.id()).collect();
    assert_eq!(
        ids,
        [
            "qm_menu_runtime",
            "qm_menu_init",
            "qm_settings_battle_sync",
            "qm_menu_urb_screens",
            "qm_settings_profile_new",
            "qm_settings_profile_update",
            "qm_input_hooks"
        ]
    );
    let Patch::Pattern(runtime) = &patches[0] else {
        panic!("a pattern patch")
    };
    assert!(runtime.payload.contains(MENU_RUNTIME) && runtime.payload.contains(INPUT_RUNTIME));
    assert!(
        crate::QM_RUNTIME_FOOTER_PAYLOAD.contains(QM_PAGE_RUNTIME),
        "the page runs from the footer, with or without a mod config"
    );
    let Patch::Pattern(init) = &patches[1] else {
        panic!("a pattern patch")
    };
    assert!(init.payload.contains(&about_lua(&about)));
    assert!(about_lua(&about).contains(&format!("version=\"{}\"", crate::QM_VERSION)));
}

/// The About tab's data is Lua that loads, with each mod's name as written.
#[test]
fn about_lists_the_mods_in_lua() {
    let lua = about_lua(&[
        AboutMod {
            id: "a".into(),
            name: "Mod's \"A\"".into(),
            version: "2.1.0".into(),
        },
        AboutMod {
            id: "b".into(),
            name: "B".into(),
            version: String::new(),
        },
    ]);
    assert!(lua.starts_with("{version=") && lua.contains("mods={{id=\"a\""));
    assert!(lua.contains("{id=\"b\",name=\"B\",version=\"\"}"));
}

/// The old main-menu buttons and screens are gone: QuarterMaster's page takes the game's Mods
/// page, and the old screen numbers open its tabs.
#[test]
fn the_old_screens_are_gone() {
    for gone in [
        "registerMainMenuButton",
        "drawMainMenuButton",
        "registerModModesButtons",
        "drawModOptions",
    ] {
        assert!(!MENU_RUNTIME.contains(gone), "{gone}");
    }
    assert!(!INPUT_RUNTIME.contains("drawControlsMenu"));
    assert!(
        QM_PAGE_RUNTIME.contains("[85] = \"operations\", [86] = \"settings\", [87] = \"controls\"")
    );
}
