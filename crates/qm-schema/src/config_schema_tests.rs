use super::*;

#[test]
fn test_parse_declarative_config_toml_with_mixed_options() {
    let toml = r#"
[config]
id = "tactical_overhaul"
name = "Tactical Overhaul"

[[config.options]]
id = "squad_limit"
label = "Squad Size Limit"
type = "cycle"
options = [6, 8, 10, 12, "OFF"]
labels = ["6", "8", "10", "12", "OFF"]
default = 6
description = "Exposed soldier threshold"

[[config.options]]
id = "smart_move"
label = "Smart Squad Move"
type = "checkbox"
default = true
description = "Cover distribution and overwatch"
aliases = ["smartMoveEnabled"]

[[config.modes]]
id = "custom_op"
title = "Custom Operation"
subtitle = "Assault on Carentan"
description = "Airborne drop"
priority = 80
on_click = "page:briefing"

[[config.pages]]
id = "briefing"
title = "Operation Briefing"
type = "info"
content = "Intel reports strong resistance."
action_label = "DEPLOY"
action_on_click = "startCustomOperation"
"#;

    let schema = ModConfigSchema::from_toml_str(toml).expect("Failed to parse config TOML");
    assert_eq!(schema.mod_id.as_deref(), Some("tactical_overhaul"));
    assert_eq!(schema.name, "Tactical Overhaul");
    assert_eq!(schema.options.len(), 2);
    assert_eq!(schema.modes.len(), 1);
    assert_eq!(schema.pages.len(), 1);

    // Option 1: Cycle with mixed numbers and strings
    let opt1 = &schema.options[0];
    assert_eq!(opt1.id, "squad_limit");
    assert_eq!(opt1.option_type, ConfigOptionType::Cycle);
    assert_eq!(opt1.options.len(), 5);
    assert_eq!(opt1.options[0], ConfigValue::Number(6.0));
    assert_eq!(opt1.options[4], ConfigValue::String("OFF".into()));
    assert_eq!(opt1.default, Some(ConfigValue::Number(6.0)));

    // Option 2: Checkbox with aliases
    let opt2 = &schema.options[1];
    assert_eq!(opt2.id, "smart_move");
    assert_eq!(opt2.aliases, vec!["smartMoveEnabled".to_string()]);

    // Mode 1
    let mode1 = &schema.modes[0];
    assert_eq!(mode1.id, "custom_op");
    assert_eq!(mode1.title, "Custom Operation");
    assert_eq!(mode1.priority, Some(80));

    // Page 1
    let page1 = &schema.pages[0];
    assert_eq!(page1.id, "briefing");
    assert_eq!(page1.action_label.as_deref(), Some("DEPLOY"));
}

#[test]
fn a_submenu_holds_the_options_that_name_it() {
    let toml = r#"
id = "example_mod"
name = "Example Mod"

[[options]]
id = "speed"
label = "Speed"
type = "checkbox"
default = true

[[options]]
id = "advanced"
label = "Advanced"
type = "submenu"
description = "Finer settings"

[[options]]
id = "advanced_flag"
label = "Flag"
type = "checkbox"
default = false
submenu = "advanced"
"#;
    let schema = ModConfigSchema::from_toml_str(toml).unwrap();
    assert_eq!(schema.options[1].option_type, ConfigOptionType::Submenu);
    assert_eq!(schema.options[1].default, None);
    assert_eq!(schema.options[0].submenu, None);
    assert_eq!(schema.options[2].submenu.as_deref(), Some("advanced"));

    // The game and the launcher get the key; an option outside a submenu leaves it out.
    let json = serde_json::to_value(&schema).unwrap();
    assert_eq!(json["options"][1]["option_type"], "submenu");
    assert_eq!(json["options"][2]["submenu"], "advanced");
    assert!(json["options"][0].get("submenu").is_none());
}

#[test]
fn only_what_the_player_changed_is_stored() {
    let toml = r#"
[[options]]
id = "a"
label = "A"
default = true

[[options]]
id = "b"
label = "B"
default = true

[[options]]
id = "n"
label = "N"
type = "slider"
min = 0
max = 10
default = 5

[[options]]
id = "bare"
label = "No default"
type = "text"
"#;
    let schema = ModConfigSchema::from_toml_str(toml).unwrap();
    let old = "return {m={a=true,b=1,n=7,bare=\"x\",gone=3},other={a=true}}";
    let mut store = ModSettingsStore::from_lua_str(old).unwrap();
    assert!(store.drop_defaults("m", &schema));
    let mut left: Vec<&str> = store.mods["m"].keys().map(String::as_str).collect();
    left.sort();
    // b is a switch stored as 1; an option without a default or not in the config stays.
    assert_eq!(left, ["bare", "gone", "n"]);
    assert_eq!(store.mods["other"].len(), 1);
    assert!(!store.drop_defaults("m", &schema));
    assert!(!store.drop_defaults("absent", &schema));

    // The safe reset keeps valid choices and stores no defaults.
    let entry = store.mods.get_mut("m").unwrap();
    entry.insert("n".into(), ConfigValue::Number(50.0));
    entry.insert("a".into(), ConfigValue::Bool(false));
    store.safe_reset_mod("m", &schema);
    let mut left: Vec<&str> = store.mods["m"].keys().map(String::as_str).collect();
    left.sort();
    assert_eq!(left, ["a", "bare"]);
}
