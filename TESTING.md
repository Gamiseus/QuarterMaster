# Testing QuarterMaster

Nothing here starts the game.

## Rust

```powershell
cargo test --workspace
```

This runs the unit and integration tests of every crate. One crate's unit tests: `cargo test -p <crate> --lib`. One integration program: `cargo test -p qm-core --test suite`, narrowed by name with a filter such as `golden::`.

Some tests use the game's own files when they are there (see below). Without them those tests are skipped, so the command passes on a machine that has none of them.

## Launcher

```powershell
cd launcher-ui
npm install
npm run check
```

`npm run check` type-checks the launcher, `npm test` runs its unit tests and `npm run e2e` its browser tests against the mock backend. To try it without the game, `npm run dev:mock` serves it in a browser against sample data.

## Tests that use the game's files

QuarterMaster patches a game whose files are not in this repository, so some tests check QuarterMaster against the real game. They look for:

- `game/`: the game's install folder, with `mnb.exe` and `lua51.dll`, next to the repository folder or inside it.
- `decompile/`: the game's Lua files as plain text, next to the repository folder, with their folders kept (`main.lua`, `includes/...`). `mnb.exe` is a LÖVE game: the archive at the end of the exe opens as a zip and holds them.
- A Lua interpreter on the `PATH` (`luajit`, `lua5.1` or `lua`).

A test whose files are missing prints that it was skipped and passes. Run these tests with the files in place before sending a change to the code they cover.

| Needs | What the tests check | Where (tests in the file that need it) |
| --- | --- | --- |
| `game/lua51.dll` | QuarterMaster's Lua runs on the game's own LuaJIT: the startup code and footer, patched files that must compile, crash evidence, the save guard, asset loading, vehicle turrets | qm-core: `src/compile.rs` (35), `src/prepare/tests.rs` (2), `tests/suite/auto_assets_10k_stress.rs` (6). qm-manager: `src/conflict.rs` (1), `src/diagnostics_extra_tests.rs` (2), `src/resolution_tests.rs` (1), `src/save_cleanup.rs` (3). qm-service `tests/suite/`: `engine.rs` (1), `launch.rs` (2), `load_order.rs` (3), `patch_tools.rs` (1), `saves.rs` (1), `vehicle_view.rs` (3) |
| `game/mnb.exe` and `game/lua51.dll` | The map preview builds and draws every Campaign sector, Classic battle and event on the game's own code | qm-service `tests/suite/map_preview.rs` (1) |
| `decompile/` | QuarterMaster's hooks and catalogues still fit the game's code: the code each hook wraps is there, and names, numbers and images credited to the game are the game's; the templates lint clean against the game | qm-core `src/patch/`: `art.rs` (2), `buffs.rs` (1), `campaign.rs` (1), `civilians.rs` (1), `darkness.rs` (1), `debrief.rs` (1), `events_combat_tests.rs` (3), `faction_tests.rs` (4), `map.rs` (3), `objectives.rs` (1), `ordnance.rs` (8), `pools.rs` (1), `runtime_tests.rs` (1), `vehicles.rs` (3), `waves.rs` (1), `weapons_tests.rs` (1); qm-core `src/compile.rs` (1). qm-schema `src/faction/tests.rs` (3). qm-service `src/ops/map_preview.rs` (2), `src/ops/vehicle_run.rs` (1). qm-manager `tests/templates.rs` (1) |
| A Lua interpreter (and `decompile/`) | Faction patches applied to the game's sources run as Lua | qm-core `src/patch/faction_tests.rs` (4) |

The launcher's unit and browser tests need none of these.

## The full gate

`check.ps1` runs everything above, the lints and the release builds.

## Checking a mod

To test a mod rather than QuarterMaster, use `qm lint <mod>` and `qm validate`. The [modding wiki](https://gamiseus.github.io/wiki/) covers both under testing and debugging.
