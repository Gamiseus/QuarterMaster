# Working on QuarterMaster

## Set up once

1. [Rust](https://rustup.rs). The right version is fetched the first time you build.
2. [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with "Desktop development with C++".
3. [Node.js](https://nodejs.org) 20 or newer.

Windows only. `build` tells you when one of these is missing.

## Build

```powershell
.\build
```

The installer, the portable zip and the language packs are then in `dist\`. The first build takes several minutes, later ones about a minute.

| Command | What it does |
| --- | --- |
| `.\build` | Builds a release into `dist\` |
| `.\build programs` | Builds only the programs, into `target\release\`: `qm-launcher.exe`, `qm.exe` and the loader, `qm_winmm.dll` |
| `.\build dev` | Starts the launcher from source. Its window follows your edits in `launcher-ui\` |
| `.\build test` | Runs the tests |
| `.\build site` | Builds the program that makes the website |
| `.\build clean` | Deletes everything the commands above made |

To try the launcher's pages in a browser, without the game: `npm run dev:mock` in `launcher-ui`. It uses sample data.

Set `QM_GAME_DIR` to your game folder and each build copies the new loader there as `winmm.dll`.

## Change something

Edit the file and build. Files made from other files are written again by every build, so leave these alone:

- `launcher-ui\src\lib\bindings.ts`, from the commands in `crates\qm-launcher`
- `schemas\*.json`, from `crates\qm-schema` (all but `faction.schema.json`, which is written by hand)
- `languages\example\` and the `qm.` texts in `launcher-ui\src\locales\en.json`, from the messages in the code
- `crates\qm-launcher\installer\languages.nsh`, from `languages\`

Commit them with your change when a build altered them.

| To change | Look in |
| --- | --- |
| The launcher's pages | `launcher-ui\src` |
| Texts in the launcher | `launcher-ui\src\locales\en.json` |
| What the launcher does | `crates\qm-service`, `crates\qm-manager` |
| How mods are loaded and patched | `crates\qm-core` |
| The keys of `mod.json`, `qm.toml` and `faction.toml` | `crates\qm-schema` |
| The `qm` command | `crates\qm-cli` |
| The library loaded with the game | `crates\qm-win` |
| Mod templates | `templates` |
| Translations | `languages`, see [TRANSLATING.md](TRANSLATING.md) |

## Set the version

The version is one line in `Cargo.toml`, under `[workspace.package]`. Give `CHANGELOG.md` a section with the same number, then build.

A build without the project's release key is unsigned. It works the same, but launchers don't take it as an update. If you publish your own fork, that is what you want.

## Tests

`.\build test` runs them all in under a minute once they are compiled. Nothing starts the game.

The suite is small on purpose. Add a test for something that would lose a player's data, stop the game from starting, or break a whole feature. One good case is enough. Leave out tests of exact texts, colours, markup or the order of a list, and files of expected output that have to be made again after each change.

Some tests check QuarterMaster against the game itself. They need `game\` (a copy of the game's folder) and `decompile\` (the game's Lua files, from the archive at the end of `mnb.exe`) next to this repository, and are skipped without them.

## Leave nothing behind

- Put scratch files, copies and test worlds in your temp folder, not in the repository, and delete them when you are done.
- Delete a branch when it is merged or given up, here and on GitHub. Delete extra worktrees the same way.
- If a temporary copy or branch has to stay for a while, say so in its pull request or issue: what it is, and when it can go.
- When a change makes a file, a script, a test or a text unused, delete it in the same change.
- `.\build clean` removes what the build, the tests and their tools leave.
