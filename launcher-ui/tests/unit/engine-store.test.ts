import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: string, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });

/** The files on "disk", by path. */
const disk = new Map<string, string>();
const hashOf = (t: string) => `h${t.length}:${t}`;

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    engineProjects: vi.fn(() => ok({ workspace_set: true, projects: [{ folder: "Mod", name: "Mod", id: "mod", version: "1.0.0", kind: "patch", in_library: false, last_check: null }] })),
    engineLibraryMods: vi.fn(() => ok([])),
    engineSymbols: vi.fn(() => ok([])),
    engineTree: vi.fn(() => ok({ entries: [...disk.keys()].map((path) => ({ path, folder: false, size_bytes: 1, kind: "toml" })), truncated: false })),
    engineFileRead: vi.fn((_f: string, path: string) => {
      const text = disk.get(path);
      return text === undefined ? err("not_found", "gone") : ok({ path, text, hash: hashOf(text), crlf: false, bom: false });
    }),
    engineFileWrite: vi.fn((_f: string, req: { path: string; text: string; expected_hash: string | null }) => {
      const now = disk.get(req.path);
      if (req.expected_hash !== null && (now === undefined || hashOf(now) !== req.expected_hash)) return err("conflict", "changed");
      disk.set(req.path, req.text);
      return ok({ path: req.path, text: req.text, hash: hashOf(req.text), crlf: false, bom: false });
    }),
    engineCheck: vi.fn((_f: string, path: string, text: string) =>
      ok({
        diagnostics: text.includes("bad") ? [{ path, line: 1, column: 1, end_line: null, end_column: null, severity: "error", message: "bad", source: "toml" }] : [],
        lua_checked: true,
      }),
    ),
    engineLint: vi.fn(() => ok({ passed: true, diagnostics: [], patch_count: 0, matched_patches: 0, zero_match_patches: 0, capabilities: [], game_checked: true })),
    templateCreate: vi.fn(() => ok("Kit")),
    templateAdd: vi.fn(() => ok([])),
    studioGameFiles: vi.fn(() => ok({ game_ready: true, files: [] })),
    studioPatchIds: vi.fn(() => ok([])),
    studioPreview: vi.fn(() => err("invalid_input", "no game")),
    studioPatches: vi.fn(() =>
      ok({
        hash: "h",
        mod_id: "mod",
        long_form: false,
        patches: [
          {
            at: { file: "qm.toml", form: "short", kind: "module", index: 0 },
            draft: { kind: "module", id: "mod:main", name: "Main", group: "", target: [], pattern: "", position: "", payload: "", match_indent: null, times: null, requires: [], before: [], after: [], on_failure: "", source: ["main.lua"], load_before: "" },
            editable: true,
          },
        ],
      }),
    ),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { CHECK_DELAY_MS, engine } from "../../src/lib/stores/engine.svelte";
import { structures } from "../../src/lib/stores/structures.svelte";
import { studio } from "../../src/lib/stores/studio.svelte";

const template = {
  id: "keybind",
  name: "A keybind",
  part: 25,
  part_title: "Code and Lua",
  order: 3,
  section: "Keybinds",
  anchor: "keybinds",
  wiki_url: "https://gamiseus.github.io/wiki/settings-keybinds-and-menus/#keybinds",
  summary: "A key.",
  open: "config.toml",
  try_next: [],
  aliases: [],
  examples: [],
  files: ["config.toml", "keybind.lua", "mod.json", "qm.toml"],
};

async function openMod() {
  await engine.load();
  await engine.select({ kind: "workspace", folder: "Mod" });
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  disk.clear();
  disk.set("qm.toml", "a = 1\n");
  disk.set("notes.md", "# Notes\n");
  engine.clear();
  engine.projects = null;
  engine.pendingLeave = null;
  engine.templateDialog = null;
  app.mode = "engine";
  app.page = "mods";
  app.leaveGuard = null;
});

afterEach(() => {
  vi.useRealTimers();
});

describe("engine store", () => {
  it("checks after typing pauses, and drops answers for older text", async () => {
    await openMod();
    await vi.advanceTimersByTimeAsync(0);
    vi.mocked(commands.engineCheck).mockClear();
    engine.edit("qm.toml", "bad");
    engine.edit("qm.toml", "bad = 2");
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS - 1);
    expect(commands.engineCheck).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(commands.engineCheck).toHaveBeenCalledTimes(1);
    expect(engine.activeFile?.problems).toHaveLength(1);

    // A slow answer for "bad" arrives after the answer for the fixed text: it is dropped.
    let release: (v: unknown) => void = () => {};
    vi.mocked(commands.engineCheck).mockImplementationOnce(() => new Promise((r) => (release = r)) as never);
    engine.edit("qm.toml", "bad again");
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    engine.edit("qm.toml", "fine = 1");
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    expect(engine.activeFile?.problems).toHaveLength(0);
    release({ status: "ok", data: { diagnostics: [{ path: "qm.toml", line: 1, column: 1, end_line: null, end_column: null, severity: "error", message: "old", source: "toml" }], lua_checked: true } });
    await vi.advanceTimersByTimeAsync(0);
    expect(engine.activeFile?.problems).toHaveLength(0);
  });

  it("saves with the hash it read, then runs the full check", async () => {
    await openMod();
    engine.edit("qm.toml", "a = 2\n");
    expect(engine.hasUnsaved).toBe(true);
    await engine.saveAndCheck("qm.toml");
    expect(disk.get("qm.toml")).toBe("a = 2\n");
    expect(vi.mocked(commands.engineFileWrite).mock.calls[0][1]).toMatchObject({ expected_hash: hashOf("a = 1\n") });
    expect(engine.hasUnsaved).toBe(false);
    expect(commands.engineLint).toHaveBeenCalledWith("Mod");
    expect(engine.lint?.passed).toBe(true);
  });

  it("refuses to save over a file that changed on disk, until asked to keep mine", async () => {
    await openMod();
    engine.edit("qm.toml", "mine = 1\n");
    disk.set("qm.toml", "theirs = 1\n");
    expect(await engine.save("qm.toml")).toBe(false);
    expect(engine.activeFile?.changedOnDisk).toBe(true);
    expect(disk.get("qm.toml")).toBe("theirs = 1\n");
    expect(await engine.save("qm.toml", true)).toBe(true);
    expect(disk.get("qm.toml")).toBe("mine = 1\n");
    expect(engine.activeFile?.changedOnDisk).toBe(false);
  });

  it("ignores events until the Mod Engine has been opened", () => {
    engine.handle({ type: "invalidated", scope: "mods" });
    expect(commands.engineProjects).not.toHaveBeenCalled();
  });

  it("asks before unsaved edits would be lost; Don't save drops them", async () => {
    await openMod();
    expect(await engine.confirmLeave()).toBe(true);
    engine.edit("qm.toml", "mine = 1\n");
    const answer = engine.confirmLeave();
    expect(engine.pendingLeave).not.toBeNull();
    engine.discardAll();
    engine.pendingLeave?.resolve(true);
    expect(await answer).toBe(true);
    expect(engine.pendingLeave).toBeNull();
    expect(engine.activeFile?.text).toBe("a = 1\n");
    expect(engine.hasUnsaved).toBe(false);
  });

  it("drops an unsaved structure profile with the rest", async () => {
    await openMod();
    const saved = { key: "church", floor_standing: null, floor_fortified: null, zones: [] };
    structures.saved = saved;
    structures.profile = { ...saved, floor_standing: 40 };
    expect(engine.hasUnsaved).toBe(true);
    engine.discardAll();
    expect(engine.hasUnsaved).toBe(false);
    expect(structures.profile?.floor_standing).toBeNull();
  });

  it("a patch from the Patches tab opens in the studio, matched with or without the mod's prefix", async () => {
    await engine.openPatch({ id: "mod", name: "Mod", version: "1.0.0" }, "main");
    expect(engine.folder).toBe("Mod");
    expect(engine.view).toBe("studio");
    expect(app.mode).toBe("engine");
    expect(studio.draft?.id).toBe("mod:main");
    expect(studio.editing?.kind).toBe("module");
    // An unsaved patch counts as unsaved work.
    studio.update({ name: "Main loop" });
    expect(engine.hasUnsaved).toBe(true);
    engine.discardAll();
    expect(studio.draft).toBeNull();
  });

  it("closes a tab and shows its left neighbour", async () => {
    await openMod();
    await engine.open("notes.md");
    expect(engine.active).toBe("notes.md");
    engine.close("notes.md");
    expect(engine.active).toBe("qm.toml");
  });

  it("an example reloads the mod's open tabs, opens its first file and checks the mod", async () => {
    await openMod();
    vi.mocked(commands.templateAdd).mockImplementationOnce(() => {
      disk.set("qm.toml", "a = 1\nb = 2\n");
      disk.set("config.toml", "k = 1\n");
      disk.set("keybind.lua", "return 1\n");
      return ok(["qm.toml", "config.toml", "keybind.lua"]);
    });
    expect(await engine.addExample(template)).toBe(true);
    expect(commands.templateAdd).toHaveBeenCalledWith("Mod", "keybind");
    expect(engine.files.find((f) => f.path === "qm.toml")?.text).toBe("a = 1\nb = 2\n");
    expect(engine.active).toBe("config.toml");
    expect(engine.tree.map((e) => e.path)).toContain("keybind.lua");
    expect(commands.engineLint).toHaveBeenCalled();
  });
});
