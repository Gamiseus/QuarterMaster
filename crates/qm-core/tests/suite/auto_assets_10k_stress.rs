#![allow(non_snake_case)]

use qm_core::patch::loader::{
    build_auto_asset_patch, discover_dir_assets, DiscoveredAsset, STEAM_SAFETY_PAYLOAD,
};
use qm_core::patch::table::PatchTable;
use qm_core::patch::Patch;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

type LuaState = c_void;

#[repr(C)]
struct LuaApi {
    luaL_newstate: unsafe extern "C" fn() -> *mut LuaState,
    lua_close: unsafe extern "C" fn(*mut LuaState),
    luaL_openlibs: unsafe extern "C" fn(*mut LuaState),
    luaL_loadbuffer:
        unsafe extern "C" fn(*mut LuaState, *const c_char, usize, *const c_char) -> c_int,
    lua_pcall: unsafe extern "C" fn(*mut LuaState, c_int, c_int, c_int) -> c_int,
    lua_tolstring: unsafe extern "C" fn(*mut LuaState, c_int, *mut usize) -> *const c_char,
    lua_gettop: unsafe extern "C" fn(*mut LuaState) -> c_int,
}

impl LuaApi {
    unsafe fn load_from(dll_path: &Path) -> Option<Self> {
        let lib = libloading::Library::new(dll_path).ok()?;
        let luaL_newstate = *lib.get(b"luaL_newstate").ok()?;
        let lua_close = *lib.get(b"lua_close").ok()?;
        let luaL_openlibs = *lib.get(b"luaL_openlibs").ok()?;
        let luaL_loadbuffer = *lib.get(b"luaL_loadbuffer").ok()?;
        let lua_pcall = *lib.get(b"lua_pcall").ok()?;
        let lua_tolstring = *lib.get(b"lua_tolstring").ok()?;
        let lua_gettop = *lib.get(b"lua_gettop").ok()?;
        std::mem::forget(lib);
        Some(Self {
            luaL_newstate,
            lua_close,
            luaL_openlibs,
            luaL_loadbuffer,
            lua_pcall,
            lua_tolstring,
            lua_gettop,
        })
    }

    unsafe fn get_error_message(&self, state: *mut LuaState) -> String {
        let top = (self.lua_gettop)(state);
        if top == 0 {
            return String::new();
        }
        let mut len = 0usize;
        let ptr = (self.lua_tolstring)(state, top, &mut len);
        if ptr.is_null() {
            String::new()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().to_string()
        }
    }
}

fn find_workspace_lua51_dll() -> Option<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../game/lua51.dll"),
        qm_schema::dev_game!().join("lua51.dll"),
        PathBuf::from("D:/WindowsGames/SteamLibrary/steamapps/common/MudandBlood/lua51.dll"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

#[test]
fn asset_names_with_long_brackets_get_a_longer_delimiter() {
    let mut assets = Vec::new();
    // Names that hold the bracket delimiters a manifest string could use.
    assets.push(DiscoveredAsset {
        rel_path: "assets/sounds/test]===]delimiter.wav".to_string(),
        category: "sounds".to_string(),
        stem: "test]===]delimiter".to_string(),
        ext: "wav".to_string(),
        default_mode: "static".to_string(),
    });
    assets.push(DiscoveredAsset {
        rel_path: "assets/music/track]====]loud.mp3".to_string(),
        category: "music".to_string(),
        stem: "track]====]loud".to_string(),
        ext: "mp3".to_string(),
        default_mode: "stream".to_string(),
    });

    let patch = build_auto_asset_patch("stress_mod", Path::new("D:/TestMod"), &assets, 50)
        .expect("should generate patch");

    let payload = match patch {
        Patch::Pattern(p) => p.payload,
        _ => panic!("Expected Pattern patch"),
    };

    // The manifest string must use a bracket level that does not collide with ]===] or ]====]
    assert!(
        payload.contains("[=====[") && payload.contains("]=====]"),
        "Bracket delimiter must automatically scale to avoid collision with filenames"
    );

    // Verify it doesn't contain individual function calls per asset
    assert_eq!(payload.matches("_G.__qm_auto_asset(").count(), 0);
    assert_eq!(payload.matches("_G.__qm_auto_asset_manifest(").count(), 1);
}

#[test]
fn discovered_assets_come_sorted() {
    let temp = TempDir::new().unwrap();
    let mod_dir = temp.path();
    let sounds_dir = mod_dir.join("assets").join("sounds");
    let music_dir = mod_dir.join("assets").join("music");
    let sprites_dir = mod_dir.join("assets").join("sprites");
    std::fs::create_dir_all(&sounds_dir).unwrap();
    std::fs::create_dir_all(&music_dir).unwrap();
    std::fs::create_dir_all(&sprites_dir).unwrap();

    const FILE_COUNT: usize = 30;
    for i in 1..=FILE_COUNT {
        let p = match i % 3 {
            0 => sounds_dir.join(format!("sfx_{i}.wav")),
            1 => music_dir.join(format!("theme_{i}.ogg")),
            _ => sprites_dir.join(format!("icon_{i}.png")),
        };
        std::fs::write(&p, b"x").unwrap();
    }

    let discovered = discover_dir_assets(mod_dir);
    assert_eq!(discovered.len(), FILE_COUNT, "every asset is discovered");

    // Verify sorted order
    for w in discovered.windows(2) {
        assert!(w[0].rel_path <= w[1].rel_path);
    }
}

#[test]
fn test_10k_assets_lua_compilation_and_execution_against_real_lua51_dll() {
    let dll_path = match find_workspace_lua51_dll() {
        Some(p) => p,
        None => {
            eprintln!("[SKIP] lua51.dll not found in workspace or game folder");
            return;
        }
    };

    let lua = unsafe { LuaApi::load_from(&dll_path) }.expect("Failed to load lua51.dll exports");

    let state = unsafe { (lua.luaL_newstate)() };
    assert!(!state.is_null(), "Failed to create lua state");
    unsafe { (lua.luaL_openlibs)(state) };

    // 1. Load mock love environment
    let mock_env = r#"
        print = function(...) end
        love = {
            audio = {
                newSource = function(fd, mode)
                    return { type = "source", mode = mode, stop = function() end }
                end,
            },
            graphics = {
                newImage = function(fd)
                    return { type = "image", getWidth = function() return 10 end, getHeight = function() return 10 end }
                end,
            },
            filesystem = {
                newFileData = function(bytes, name)
                    return { type = "filedata", name = name }
                end,
            },
        }
    "#;
    let mock_c = CString::new(mock_env).unwrap();
    let name_c = CString::new("mock_env").unwrap();
    let res =
        unsafe { (lua.luaL_loadbuffer)(state, mock_c.as_ptr(), mock_env.len(), name_c.as_ptr()) };
    assert_eq!(res, 0, "mock_env syntax error: {}", unsafe {
        lua.get_error_message(state)
    });
    let pcall_res = unsafe { (lua.lua_pcall)(state, 0, 0, 0) };
    assert_eq!(pcall_res, 0, "mock_env runtime error: {}", unsafe {
        lua.get_error_message(state)
    });

    // 2. Load and run STEAM_SAFETY_PAYLOAD (which includes auto-asset runtime)
    let safety_c = CString::new(STEAM_SAFETY_PAYLOAD).unwrap();
    let safety_name = CString::new("steam_safety").unwrap();
    let res = unsafe {
        (lua.luaL_loadbuffer)(
            state,
            safety_c.as_ptr(),
            STEAM_SAFETY_PAYLOAD.len(),
            safety_name.as_ptr(),
        )
    };
    assert_eq!(res, 0, "steam_safety syntax error: {}", unsafe {
        lua.get_error_message(state)
    });
    let pcall_res = unsafe { (lua.lua_pcall)(state, 0, 0, 0) };
    assert_eq!(pcall_res, 0, "steam_safety runtime error: {}", unsafe {
        lua.get_error_message(state)
    });

    // 3. Build a 10,000-asset patch and apply it to a mock main.lua
    let mut assets = Vec::with_capacity(10500);
    for i in 1..=10000 {
        assets.push(DiscoveredAsset {
            rel_path: format!("assets/sounds/vo/axis/call_{i}.wav"),
            category: "sounds/vo".to_string(),
            stem: format!("call_{i}"),
            ext: "wav".to_string(),
            default_mode: "stream".to_string(),
        });
    }

    let patch = build_auto_asset_patch("huge_mod", Path::new("D:/MockDir"), &assets, 50)
        .expect("should generate patch");

    let mut table = PatchTable::default();
    table.targets.insert("main.lua".to_string());
    table
        .patches
        .push((patch, 50, PathBuf::from("huge_mod/qm.toml")));

    let mock_main = r#"
function love.load()
  local start_time = 0
  setOptionVolume()
  print("game loaded successfully")
end
"#;

    let (patched_main, _, records) = table
        .apply_patches_offline("main.lua", mock_main)
        .expect("patch application should succeed");

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].matched_count, 1);

    // 4. Test compilation of patched main.lua with lua51.dll
    // One call per asset made this step fail with:
    // "Syntax error: main.lua:7990: control structure too long near 'end'"
    let main_c = CString::new(patched_main.as_str()).unwrap();
    let main_name = CString::new("main.lua").unwrap();
    let res = unsafe {
        (lua.luaL_loadbuffer)(
            state,
            main_c.as_ptr(),
            patched_main.len(),
            main_name.as_ptr(),
        )
    };
    assert_eq!(
        res,
        0,
        "FATAL: main.lua failed to compile under LuaJIT with 10k assets: {}",
        unsafe { lua.get_error_message(state) }
    );

    // 5. Execute patched main.lua to verify runtime execution of love.load()
    let pcall_res = unsafe { (lua.lua_pcall)(state, 0, 0, 0) };
    assert_eq!(
        pcall_res,
        0,
        "Runtime error during script execution: {}",
        unsafe { lua.get_error_message(state) }
    );

    // Execute love.load() which triggers the manifest auto-loader
    let trigger = r#"
        local mem_before = collectgarbage("count")
        setOptionVolume = function() end
        love.load()
        collectgarbage("collect")
        local mem_after = collectgarbage("count")
        -- 10,000 assets metadata in Lua tables should consume less than 15 MB
        assert((mem_after - mem_before) < 15000, "Memory delta after loading 10k assets must remain small")
    "#;
    let trigger_c = CString::new(trigger).unwrap();
    let trigger_name = CString::new("trigger").unwrap();
    let res = unsafe {
        (lua.luaL_loadbuffer)(
            state,
            trigger_c.as_ptr(),
            trigger.len(),
            trigger_name.as_ptr(),
        )
    };
    assert_eq!(res, 0);
    let pcall_res = unsafe { (lua.lua_pcall)(state, 0, 0, 0) };
    assert_eq!(
        pcall_res,
        0,
        "Runtime error during love.load() execution of 10,000+ assets: {}",
        unsafe { lua.get_error_message(state) }
    );

    // 6. Clean up Lua state
    unsafe { (lua.lua_close)(state) };
}

#[test]
fn test_multi_mod_10k_asset_layering_and_priority_override() {
    let dll_path = match find_workspace_lua51_dll() {
        Some(p) => p,
        None => return,
    };

    let lua = unsafe { LuaApi::load_from(&dll_path) }.expect("Failed to load lua51.dll");
    let state = unsafe { (lua.luaL_newstate)() };
    unsafe { (lua.luaL_openlibs)(state) };

    let mock_env = r#"
        print = function(...) end
        love = {
            audio = {
                newSource = function(fd, mode)
                    return { type = "source", mode = mode, name = fd.name, bytes = fd.bytes }
                end
            },
            graphics = { newImage = function(fd) return { type = "image", name = fd.name } end },
            filesystem = {
                newFileData = function(bytes, name)
                    return { type = "filedata", name = name, bytes = bytes }
                end
            },
        }
    "#;
    let mock_c = CString::new(mock_env).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            mock_c.as_ptr(),
            mock_env.len(),
            b"mock\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
        let s_c = CString::new(STEAM_SAFETY_PAYLOAD).unwrap();
        (lua.luaL_loadbuffer)(
            state,
            s_c.as_ptr(),
            STEAM_SAFETY_PAYLOAD.len(),
            b"safety\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    // Create temp directory with 2 dummy files so Lua's io.open can read them
    let temp = TempDir::new().unwrap();
    let mod_a_dir = temp.path().join("mod_a");
    let mod_b_dir = temp.path().join("mod_b");
    let snd_a = mod_a_dir.join("assets").join("sounds");
    let snd_b = mod_b_dir.join("assets").join("sounds");
    std::fs::create_dir_all(&snd_a).unwrap();
    std::fs::create_dir_all(&snd_b).unwrap();

    std::fs::write(snd_a.join("garand1.wav"), b"mod_a_garand").unwrap();
    std::fs::write(snd_b.join("garand1.wav"), b"mod_b_garand").unwrap();

    // Mod A has 6,000 assets, Mod B has 6,000 assets
    let mut assets_a = Vec::with_capacity(6000);
    let mut assets_b = Vec::with_capacity(6000);

    assets_a.push(DiscoveredAsset {
        rel_path: "assets/sounds/garand1.wav".to_string(),
        category: "sounds".to_string(),
        stem: "garand1".to_string(),
        ext: "wav".to_string(),
        default_mode: "static".to_string(),
    });
    assets_b.push(DiscoveredAsset {
        rel_path: "assets/sounds/garand1.wav".to_string(),
        category: "sounds".to_string(),
        stem: "garand1".to_string(),
        ext: "wav".to_string(),
        default_mode: "static".to_string(),
    });

    for i in 2..=6000 {
        assets_a.push(DiscoveredAsset {
            rel_path: format!("assets/sounds/sfx_a_{i}.wav"),
            category: "sounds".to_string(),
            stem: format!("sfx_a_{i}"),
            ext: "wav".to_string(),
            default_mode: "static".to_string(),
        });
        assets_b.push(DiscoveredAsset {
            rel_path: format!("assets/sounds/sfx_b_{i}.wav"),
            category: "sounds".to_string(),
            stem: format!("sfx_b_{i}"),
            ext: "wav".to_string(),
            default_mode: "static".to_string(),
        });
    }

    let patch_a = build_auto_asset_patch("mod_a", &mod_a_dir, &assets_a, 20).unwrap();
    let patch_b = build_auto_asset_patch("mod_b", &mod_b_dir, &assets_b, 80).unwrap();

    let mut table = PatchTable::default();
    table.targets.insert("main.lua".to_string());
    table.patches.push((patch_a, 20, mod_a_dir.join("qm.toml")));
    table.patches.push((patch_b, 80, mod_b_dir.join("qm.toml")));

    let mock_main = r#"
garand1 = { type = "source", name = "vanilla_garand" }
function love.load()
  setOptionVolume()
end
"#;

    let (patched, _, records) = table
        .apply_patches_offline("main.lua", mock_main)
        .expect("should apply layered patches");

    assert_eq!(records.len(), 2, "Both mod auto-asset patches must apply");

    let main_c = CString::new(patched.as_str()).unwrap();
    let res = unsafe {
        (lua.luaL_loadbuffer)(
            state,
            main_c.as_ptr(),
            patched.len(),
            b"main.lua\0".as_ptr() as _,
        )
    };
    assert_eq!(
        res,
        0,
        "Layered 12,000 assets must compile in LuaJIT: {}",
        unsafe { lua.get_error_message(state) }
    );

    let pcall_res = unsafe { (lua.lua_pcall)(state, 0, 0, 0) };
    assert_eq!(pcall_res, 0);

    // Call love.load() and verify that mod_b (higher priority: 80) won over mod_a (priority: 20)
    let verify = r#"
        setOptionVolume = function() end
        love.load()
        assert(garand1 ~= nil, "garand1 should be loaded")
        assert(garand1.bytes == "mod_b_garand", "Mod B (priority 80) must override Mod A (priority 20), got: " .. tostring(garand1.bytes))
    "#;
    let verify_len = verify.len();
    let verify_c = CString::new(verify).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            verify_c.as_ptr(),
            verify_len,
            b"verify\0".as_ptr() as _,
        );
        let exec_res = (lua.lua_pcall)(state, 0, 0, 0);
        assert_eq!(
            exec_res,
            0,
            "Layered priority verification failed: {}",
            lua.get_error_message(state)
        );
        (lua.lua_close)(state);
    }
}

#[test]
fn test_auto_asset_does_not_clobber_unrelated_image_with_sound() {
    let dll_path = match find_workspace_lua51_dll() {
        Some(p) => p,
        None => return,
    };

    let lua = unsafe { LuaApi::load_from(&dll_path) }.expect("Failed to load lua51.dll");
    let state = unsafe { (lua.luaL_newstate)() };
    unsafe { (lua.luaL_openlibs)(state) };

    // Setup mock environment mimicking the game's actual main.lua and drawFiles.lua
    let setup = r#"
        print = function(...) end
        love = {
            audio = {
                newSource = function(fd, mode)
                    return { type = "source", mode = mode, name = fd.name, bytes = fd.bytes }
                end
            },
            graphics = {
                newImage = function(fd)
                    return {
                        type = "image",
                        name = type(fd) == "table" and fd.name or tostring(fd),
                        getWidth = function(self) return 400 end,
                        getHeight = function(self) return 200 end,
                    }
                end
            },
            filesystem = {
                newFileData = function(bytes, name)
                    return { type = "filedata", name = name, bytes = bytes }
                end
            },
        }
    "#;
    let setup_c = CString::new(setup).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            setup_c.as_ptr(),
            setup.len(),
            b"setup\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
        let s_c = CString::new(STEAM_SAFETY_PAYLOAD).unwrap();
        (lua.luaL_loadbuffer)(
            state,
            s_c.as_ptr(),
            STEAM_SAFETY_PAYLOAD.len(),
            b"safety\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    // Simulate game initialization:
    // line 325: urbLogo = love.graphics.newImage("ui/urbLogo.png")
    // line 2947: urbLogoSound = love.audio.newSource("sounds/urbLogo.wav", "stream")
    let game_init = r#"
        urbLogo = love.graphics.newImage("ui/urbLogo.png")
        urbLogoSound = love.audio.newSource("sounds/urbLogo.wav", "stream")
    "#;
    let game_init_c = CString::new(game_init).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            game_init_c.as_ptr(),
            game_init.len(),
            b"init\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    // Now a mod drops in assets/sounds/urbLogo.wav (sound swap)
    let temp = TempDir::new().unwrap();
    let mod_dir = temp.path();
    let snd_dir = mod_dir.join("assets").join("sounds");
    std::fs::create_dir_all(&snd_dir).unwrap();
    std::fs::write(snd_dir.join("urbLogo.wav"), b"custom_urb_logo_sound").unwrap();

    let mod_dir_str = mod_dir.to_string_lossy().replace('\\', "/");
    let asset_load = format!(
        r#"
        local ok = _G.__qm_auto_asset("{mod_dir_str}", "assets/sounds/urbLogo.wav", "sounds", "urbLogo", "wav", "stream")
        assert(ok == true, "auto asset should succeed")

        -- CRUCIAL INVARIANT: urbLogo must remain an IMAGE with :getWidth()
        assert(urbLogo ~= nil, "urbLogo must not be nil")
        assert(type(urbLogo) == "table" and urbLogo.type == "image", "urbLogo must remain an image object")
        local w = urbLogo:getWidth()
        assert(w == 400, "urbLogo:getWidth() must callable and return 400")

        -- urbLogoSound must have been replaced with the new custom sound
        assert(urbLogoSound ~= nil, "urbLogoSound must exist")
        assert(urbLogoSound.type == "source", "urbLogoSound must be an audio source")
        assert(urbLogoSound.bytes == "custom_urb_logo_sound", "urbLogoSound must contain custom audio bytes")
    "#
    );
    let asset_load_len = asset_load.len();
    let asset_load_c = CString::new(asset_load).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            asset_load_c.as_ptr(),
            asset_load_len,
            b"test_asset\0".as_ptr() as _,
        );
        let exec_res = (lua.lua_pcall)(state, 0, 0, 0);
        assert_eq!(
            exec_res,
            0,
            "Auto-asset type safety test failed: {}",
            lua.get_error_message(state)
        );
        (lua.lua_close)(state);
    }
}

#[test]
fn test_steam_lockdown_forcefully_neuters_stats_and_preserves_presence() {
    let dll_path = match find_workspace_lua51_dll() {
        Some(p) => p,
        None => return,
    };

    let lua = unsafe { LuaApi::load_from(&dll_path) }.expect("Failed to load lua51.dll");
    let state = unsafe { (lua.luaL_newstate)() };
    unsafe { (lua.luaL_openlibs)(state) };

    // Setup mock Steam module with presence and stats
    let mock_steam = r#"
        print = function(...) end
        raw_steam = {
            friends = {
                setRichPresence = function(k, v) return true end,
            },
            runCallbacks = function() return true end,
            userStats = {
                requestCurrentStats = function() return true end,
                uploadLeaderboardScore = function() return true end,
                setAchievement = function() return true end,
            },
            apps = {
                isDlcInstalled = function() return true end,
            }
        }
    "#;
    let mock_c = CString::new(mock_steam).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            mock_c.as_ptr(),
            mock_steam.len(),
            b"steam_mock\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
        let s_c = CString::new(STEAM_SAFETY_PAYLOAD).unwrap();
        (lua.luaL_loadbuffer)(
            state,
            s_c.as_ptr(),
            STEAM_SAFETY_PAYLOAD.len(),
            b"safety\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    let verify_forceful_lockdown = r#"
        Steam = raw_steam

        -- 1. Steam connection and rich presence remain fully functional
        assert(Steam.friends.setRichPresence('text', 'Main menu') == true, "Rich presence must remain active")
        assert(Steam.runCallbacks() == true, "Steam callbacks must run")

        -- 2. Stats and achievements are forcefully neutered (no toggle)
        assert(Steam.userStats.requestCurrentStats() == false, "requestCurrentStats must be disabled")
        local blocked = false
        Steam.userStats.uploadLeaderboardScore(1, 2, 3, 4, function(res)
            blocked = (res.success == false)
        end)
        assert(blocked == true, "Leaderboard upload must be safely blocked")
        assert(Steam.apps.isDlcInstalled() == false, "DLC check must return false")

        -- 3. Blocked globals are neutralized
        assert(uploadScoresHelper() == false, "uploadScoresHelper must return false")
        assert(steam_campaignGG() == false, "steam_campaignGG must return false")
    "#;
    let verify_c = CString::new(verify_forceful_lockdown).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            verify_c.as_ptr(),
            verify_forceful_lockdown.len(),
            b"verify\0".as_ptr() as _,
        );
        let exec_res = (lua.lua_pcall)(state, 0, 0, 0);
        assert_eq!(
            exec_res,
            0,
            "Steam forceful lockdown test failed: {}",
            lua.get_error_message(state)
        );
        (lua.lua_close)(state);
    }
}

#[test]
fn test_auto_asset_does_not_clobber_supply_crate_with_unused_asset() {
    let dll_path = match find_workspace_lua51_dll() {
        Some(p) => p,
        None => return,
    };

    let lua = unsafe { LuaApi::load_from(&dll_path) }.expect("Failed to load lua51.dll");
    let state = unsafe { (lua.luaL_newstate)() };
    unsafe { (lua.luaL_openlibs)(state) };

    let temp = TempDir::new().unwrap();
    let mod_dir = temp.path();
    let mod_dir_str = mod_dir.to_string_lossy().replace('\\', "/");
    let sprites_dir = mod_dir.join("assets").join("sprites");
    std::fs::create_dir_all(&sprites_dir).unwrap();

    // Mod has both lootCrate.png (normal size) and supplyCrate.png (massive unused vanilla asset)
    std::fs::write(sprites_dir.join("lootCrate.png"), "modded_loot_crate_38x31").unwrap();
    std::fs::write(
        sprites_dir.join("supplyCrate.png"),
        "massive_unused_373x170",
    )
    .unwrap();

    let harness = r#"
        print = function(...) end
        love = {
            filesystem = {
                newFileData = function(bytes, name)
                    return { bytes = bytes, name = name }
                end
            },
            graphics = {
                newImage = function(arg)
                    local path = (type(arg) == "string") and arg or (arg and arg.name)
                    local bytes = (type(arg) == "table") and arg.bytes or "vanilla"
                    local w, h = 38, 31
                    if path:find("supplyCrate") then w, h = 373, 170 end
                    return {
                        type = "image",
                        path = path,
                        bytes = bytes,
                        getWidth = function() return w end,
                        getHeight = function() return h end,
                    }
                end
            },
            audio = {
                newSource = function(fd, mode)
                    return { type = "source", mode = mode }
                end
            }
        }
    "#;
    let h_c = CString::new(harness).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            h_c.as_ptr(),
            harness.len(),
            b"harness\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);

        let s_c = CString::new(STEAM_SAFETY_PAYLOAD).unwrap();
        (lua.luaL_loadbuffer)(
            state,
            s_c.as_ptr(),
            STEAM_SAFETY_PAYLOAD.len(),
            b"safety\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    // Vanilla Mud and Blood line 704: supplyCrate = love.graphics.newImage("sprites/lootCrate.png")
    let vanilla_sim = r#"
        supplyCrate = love.graphics.newImage("sprites/lootCrate.png")
    "#;
    let v_c = CString::new(vanilla_sim).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            v_c.as_ptr(),
            vanilla_sim.len(),
            b"vanilla\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    // Manifest contains both files. Alphabetically, supplyCrate comes AFTER lootCrate.
    let manifest = format!(
        "\"assets/sprites/lootCrate.png\"\t\"sprites\"\t\"lootCrate\"\t\"png\"\t\"\"\n\
         \"assets/sprites/supplyCrate.png\"\t\"sprites\"\t\"supplyCrate\"\t\"png\"\t\"\"\n"
    );

    let asset_load = format!(
        r#"
        local manifest = [===[{manifest}]===]
        _G.__qm_auto_asset_manifest("{mod_dir_str}", manifest)

        -- INVARIANT: supplyCrate must be the 38x31 lootCrate image, NOT the 373x170 unused supplyCrate.png!
        assert(supplyCrate ~= nil, "supplyCrate must not be nil")
        assert(supplyCrate.bytes == "modded_loot_crate_38x31", "supplyCrate must contain lootCrate bytes, got: " .. tostring(supplyCrate.bytes))
        assert(supplyCrate:getWidth() == 38, "supplyCrate width must be 38, got: " .. tostring(supplyCrate:getWidth()))
        assert(supplyCrate:getHeight() == 31, "supplyCrate height must be 31, got: " .. tostring(supplyCrate:getHeight()))
    "#
    );
    let asset_load_len = asset_load.len();
    let asset_load_c = CString::new(asset_load).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            asset_load_c.as_ptr(),
            asset_load_len,
            b"test_crate\0".as_ptr() as _,
        );
        let exec_res = (lua.lua_pcall)(state, 0, 0, 0);
        assert_eq!(
            exec_res,
            0,
            "Supply crate regression test failed: {}",
            lua.get_error_message(state)
        );
        (lua.lua_close)(state);
    }
}

#[test]
fn test_auto_asset_ui_images_do_not_cross_category_to_sprites() {
    let dll_path = match find_workspace_lua51_dll() {
        Some(p) => p,
        None => return,
    };

    let lua = unsafe { LuaApi::load_from(&dll_path) }.expect("Failed to load lua51.dll");
    let state = unsafe { (lua.luaL_newstate)() };
    unsafe { (lua.luaL_openlibs)(state) };

    let temp = TempDir::new().unwrap();
    let mod_dir = temp.path();
    let mod_dir_str = mod_dir.to_string_lossy().replace('\\', "/");
    let sprites_dir = mod_dir.join("assets").join("sprites");
    let ui_dir = mod_dir.join("assets").join("ui");
    std::fs::create_dir_all(&sprites_dir).unwrap();
    std::fs::create_dir_all(&ui_dir).unwrap();

    // Mod contains both sprites/defensivePosition_destroyed.png (330x250)
    // and ui/defensivePosition_destroyed.png (607x609)
    std::fs::write(
        sprites_dir.join("defensivePosition_destroyed.png"),
        "sprite_bunker_330x250",
    )
    .unwrap();
    std::fs::write(
        ui_dir.join("defensivePosition_destroyed.png"),
        "ui_unused_607x609",
    )
    .unwrap();

    let harness = r#"
        print = function(...) end
        love = {
            filesystem = {
                newFileData = function(bytes, name)
                    return { bytes = bytes, name = name }
                end
            },
            graphics = {
                newImage = function(arg)
                    local path = (type(arg) == "string") and arg or (arg and arg.name)
                    local bytes = (type(arg) == "table") and arg.bytes or "vanilla"
                    local w, h = 330, 250
                    if path:find("ui/") or path:find("ui_") then w, h = 607, 609 end
                    return {
                        type = "image",
                        path = path,
                        bytes = bytes,
                        getWidth = function() return w end,
                        getHeight = function() return h end,
                    }
                end
            },
            audio = {
                newSource = function(fd, mode)
                    return { type = "source", mode = mode }
                end
            }
        }
    "#;
    let h_c = CString::new(harness).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            h_c.as_ptr(),
            harness.len(),
            b"harness\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);

        let s_c = CString::new(STEAM_SAFETY_PAYLOAD).unwrap();
        (lua.luaL_loadbuffer)(
            state,
            s_c.as_ptr(),
            STEAM_SAFETY_PAYLOAD.len(),
            b"safety\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    // Vanilla Mud and Blood main.lua:550:
    // defensivePosition_destroyed = love.graphics.newImage("sprites/defensivePosition_destroyed.png")
    let vanilla_sim = r#"
        defensivePosition_destroyed = love.graphics.newImage("sprites/defensivePosition_destroyed.png")
    "#;
    let v_c = CString::new(vanilla_sim).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            v_c.as_ptr(),
            vanilla_sim.len(),
            b"vanilla\0".as_ptr() as _,
        );
        (lua.lua_pcall)(state, 0, 0, 0);
    };

    // Manifest contains both: sprites/ first, then ui/
    let manifest = format!(
        "\"assets/sprites/defensivePosition_destroyed.png\"\t\"sprites\"\t\"defensivePosition_destroyed\"\t\"png\"\t\"\"\n\
         \"assets/ui/defensivePosition_destroyed.png\"\t\"ui\"\t\"defensivePosition_destroyed\"\t\"png\"\t\"\"\n"
    );

    let asset_load = format!(
        r#"
        local manifest = [===[{manifest}]===]
        _G.__qm_auto_asset_manifest("{mod_dir_str}", manifest)

        -- INVARIANT: defensivePosition_destroyed must remain the sprite (330x250),
        -- NOT the 607x609 UI graphic!
        assert(defensivePosition_destroyed ~= nil, "defensivePosition_destroyed must not be nil")
        assert(defensivePosition_destroyed.bytes == "sprite_bunker_330x250", "defensivePosition_destroyed must contain sprite bytes, got: " .. tostring(defensivePosition_destroyed.bytes))
        assert(defensivePosition_destroyed:getWidth() == 330, "width must be 330, got: " .. tostring(defensivePosition_destroyed:getWidth()))
        assert(defensivePosition_destroyed:getHeight() == 250, "height must be 250, got: " .. tostring(defensivePosition_destroyed:getHeight()))
    "#
    );
    let asset_load_len = asset_load.len();
    let asset_load_c = CString::new(asset_load).unwrap();
    unsafe {
        (lua.luaL_loadbuffer)(
            state,
            asset_load_c.as_ptr(),
            asset_load_len,
            b"test_ui_boundary\0".as_ptr() as _,
        );
        let exec_res = (lua.lua_pcall)(state, 0, 0, 0);
        assert_eq!(
            exec_res,
            0,
            "UI category boundary regression test failed: {}",
            lua.get_error_message(state)
        );
        (lua.lua_close)(state);
    }
}

/// Runs each chunk in a fresh state on the game's lua51.dll; Err names the chunk that failed.
fn run_chunks(chunks: &[(&str, &str)]) -> Option<Result<(), String>> {
    let lua = unsafe { LuaApi::load_from(&find_workspace_lua51_dll()?) }?;
    unsafe {
        let state = (lua.luaL_newstate)();
        (lua.luaL_openlibs)(state);
        for (name, code) in chunks {
            let c = CString::new(*code).unwrap();
            let n = CString::new(*name).unwrap();
            let failed = (lua.luaL_loadbuffer)(state, c.as_ptr(), code.len(), n.as_ptr()) != 0
                || (lua.lua_pcall)(state, 0, 0, 0) != 0;
            if failed {
                let msg = lua.get_error_message(state);
                (lua.lua_close)(state);
                return Some(Err(format!("{name}: {msg}")));
            }
        }
        (lua.lua_close)(state);
    }
    Some(Ok(()))
}

#[test]
fn a_font_file_replaces_the_games_font_at_every_size() {
    let temp = TempDir::new().unwrap();
    let mod_dir = temp.path().to_string_lossy().replace('\\', "/");
    let other_dir = temp.path().join("other");
    for (dir, bytes) in [
        (temp.path().to_path_buf(), "example_font"),
        (other_dir.clone(), "other_font"),
    ] {
        std::fs::create_dir_all(dir.join("assets/fonts")).unwrap();
        std::fs::write(dir.join("assets/fonts/impact.ttf"), bytes).unwrap();
    }
    let other_dir = other_dir.to_string_lossy().replace('\\', "/");
    let setup = r#"
        print = function(...) end
        local current = nil
        love = {
            graphics = {
                newFont = function(src, size)
                    return { type = "font", src = type(src) == "table" and src.bytes or src, size = size }
                end,
                getFont = function() return current end,
                setFont = function(f) current = f end,
            },
            filesystem = {
                newFileData = function(bytes, name) return { name = name, bytes = bytes } end,
            },
        }
    "#;
    // The game's love.load, main.lua lines 49 to 58.
    let game = r#"
        daFont = love.graphics.newFont("fonts/impact.ttf", 12)
        nonoFont = love.graphics.newFont("fonts/impact.ttf", 15)
        hugeFont = love.graphics.newFont("fonts/impact.ttf", 100)
        love.graphics.setFont(daFont)
    "#;
    let check = format!(
        r#"
        assert(_G.__qm_auto_asset("{mod_dir}", "assets/fonts/impact.ttf", "fonts", "impact", "ttf", ""))
        assert(daFont.size == 12 and nonoFont.size == 15 and hugeFont.size == 100, "sizes kept")
        for _, f in ipairs({{ daFont, nonoFont, hugeFont }}) do
            assert(f.src == "example_font", "the mod's file: " .. tostring(f.src))
        end
        assert(love.graphics.getFont() == daFont, "the current font is the new one")
        assert(rawget(_G, "impact") == nil, "no new global")
        -- A second mod's file finds them again, at the same sizes.
        assert(_G.__qm_auto_asset("{other_dir}", "assets/fonts/impact.ttf", "fonts", "impact", "ttf", ""))
        assert(daFont.src == "other_font" and daFont.size == 12 and hugeFont.size == 100, "second mod")
        -- A font the game makes later from that path is the replacement too.
        local later = love.graphics.newFont("fonts/impact.ttf", 30)
        assert(later.src == "other_font" and later.size == 30, "later font")
        "#
    );
    let Some(result) = run_chunks(&[
        ("setup", setup),
        ("prelude", STEAM_SAFETY_PAYLOAD),
        ("game", game),
        ("check", &check),
    ]) else {
        return;
    };
    result.unwrap();
}

/// A file named after a game variable that the game loaded from another file replaces nothing
/// (the guard that keeps supplyCrate, loaded from lootCrate.png); the log names the file to use.
#[test]
fn a_file_named_after_a_variable_loaded_from_another_file_is_reported() {
    let temp = TempDir::new().unwrap();
    let mod_dir = temp.path().to_string_lossy().replace('\\', "/");
    std::fs::create_dir_all(temp.path().join("assets/sprites")).unwrap();
    std::fs::write(temp.path().join("assets/sprites/m5_debris1.png"), "piece").unwrap();
    let setup = r#"
        printed = {}
        print = function(s) printed[#printed + 1] = tostring(s) end
        love = {
            graphics = {
                newImage = function(src)
                    return { type = "image", src = type(src) == "table" and src.bytes or src,
                        getWidth = function() return 10 end, getHeight = function() return 8 end }
                end,
            },
            filesystem = {
                newFileData = function(bytes, name) return { name = name, bytes = bytes } end,
            },
        }
    "#;
    let game = r#"m5_debris1 = love.graphics.newImage("sprites/m5_debris_1.png")"#;
    let check = format!(
        r#"
        _G.__qm_auto_asset("{mod_dir}", "assets/sprites/m5_debris1.png", "sprites", "m5_debris1", "png", "")
        assert(m5_debris1.src == "sprites/m5_debris_1.png", "the game's piece is kept")
        local said = table.concat(printed, "\n")
        assert(said:find("assets/sprites/m5_debris1.png replaces nothing", 1, true), said)
        assert(said:find("Name the file assets/sprites/m5_debris_1.png", 1, true), said)
        "#
    );
    let Some(result) = run_chunks(&[
        ("setup", setup),
        ("prelude", STEAM_SAFETY_PAYLOAD),
        ("game", game),
        ("check", &check),
    ]) else {
        return;
    };
    result.unwrap();
}

/// An image in the wrong one of `sprites`, `ui` and `cheevos` replaces nothing, and the log says
/// which folder it belongs in.
#[test]
fn an_image_in_the_wrong_folder_is_reported() {
    let temp = TempDir::new().unwrap();
    let mod_dir = temp.path().to_string_lossy().replace('\\', "/");
    std::fs::create_dir_all(temp.path().join("assets/sprites")).unwrap();
    for name in ["button", "crest"] {
        std::fs::write(temp.path().join(format!("assets/sprites/{name}.png")), "mine").unwrap();
    }
    let setup = r#"
        printed = {}
        print = function(s) printed[#printed + 1] = tostring(s) end
        love = {
            graphics = {
                newImage = function(src)
                    return { type = "image", src = type(src) == "table" and src.bytes or src,
                        getWidth = function() return 10 end, getHeight = function() return 8 end }
                end,
            },
            filesystem = {
                newFileData = function(bytes, name) return { name = name, bytes = bytes } end,
            },
        }
    "#;
    let game = r#"
        button = love.graphics.newImage("ui/button.png")
        crestImage = love.graphics.newImage("ui/crest.png")
    "#;
    let check = format!(
        r#"
        for _, name in ipairs({{ "button", "crest" }}) do
            _G.__qm_auto_asset("{mod_dir}", "assets/sprites/" .. name .. ".png", "sprites", name, "png", "")
            local said = table.concat(printed, "\n")
            assert(said:find("assets/sprites/" .. name .. ".png replaces nothing", 1, true), said)
            assert(said:find("Name the file assets/ui/" .. name .. ".png", 1, true), said)
        end
        assert(button.src == "ui/button.png" and crestImage.src == "ui/crest.png", "the game's are kept")
        "#
    );
    let Some(result) = run_chunks(&[
        ("setup", setup),
        ("prelude", STEAM_SAFETY_PAYLOAD),
        ("game", game),
        ("check", &check),
    ]) else {
        return;
    };
    result.unwrap();
}
