import { CompletionContext } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import type { EngineEntry, EngineSymbol } from "../../src/lib/bindings";
import { factionKeys, luaNames, manifestKeys, patchFileKeys, tomlKeysFor, tomlTableAt } from "../../src/lib/engine/complete";
import { completionFor } from "../../src/lib/engine/completion";
import { firstFile, offsetOf, rangeOf } from "../../src/lib/engine/text";
import { cleanName, parentOf, treeRows } from "../../src/lib/engine/tree";

describe("text positions", () => {
  const text = "ab\ncdef\n\nxyz";

  it("finds the offset of a line and column, clamped to the line and the text", () => {
    expect(offsetOf(text, 1, 1)).toBe(0);
    expect(offsetOf(text, 2, 3)).toBe(5);
    expect(offsetOf(text, 2, null)).toBe(3);
    expect(offsetOf(text, 2, 99)).toBe(7);
    expect(offsetOf(text, 4, 2)).toBe(10);
    expect(offsetOf(text, 9, 1)).toBe(text.length);
    expect(offsetOf(text, 0, 1)).toBe(0);
  });

  it("covers a span, a whole line without a column, or one character at a column", () => {
    expect(rangeOf(text, { line: 2, column: 1, end_line: 2, end_column: 3 })).toEqual({ from: 3, to: 5 });
    expect(rangeOf(text, { line: 2, column: null, end_line: null, end_column: null })).toEqual({ from: 3, to: 7 });
    expect(rangeOf(text, { line: 4, column: 3, end_line: null, end_column: null })).toEqual({ from: 11, to: 12 });
    expect(rangeOf(text, { line: null, column: null, end_line: null, end_column: null })).toBeNull();
  });

  it("opens qm.toml first, then mod.json, faction.toml, config.toml, else the first text file", () => {
    expect(firstFile(["README.md", "mod.json", "qm.toml"])).toBe("qm.toml");
    expect(firstFile(["README.md", "MOD.JSON"])).toBe("MOD.JSON");
    expect(firstFile(["faction.toml", "config.toml"])).toBe("faction.toml");
    expect(firstFile(["assets/a.png", "includes/a.lua"])).toBe("includes/a.lua");
    expect(firstFile(["assets/a.png"])).toBeNull();
  });
});

describe("file tree", () => {
  const e = (path: string, folder = false): EngineEntry => ({ path, folder, size_bytes: 0, kind: folder ? "other" : "lua" });
  const entries = [e("z.lua"), e("includes", true), e("includes/b.lua"), e("includes/A.lua"), e("assets", true), e("includes/sub", true), e("includes/sub/c.lua")];

  it("lists folders before files at each level, by name, with depth", () => {
    expect(treeRows(entries, new Set()).map((r) => `${r.depth}:${r.name}`)).toEqual([
      "0:assets",
      "0:includes",
      "1:sub",
      "2:c.lua",
      "1:A.lua",
      "1:b.lua",
      "0:z.lua",
    ]);
  });

  it("leaves out what a closed folder holds", () => {
    expect(treeRows(entries, new Set(["includes"])).map((r) => r.name)).toEqual(["assets", "includes", "z.lua"]);
  });

  it("cleans names for new files: slashes, spaces, dots", () => {
    expect(cleanName(" includes\\new.lua ")).toBe("includes/new.lua");
    expect(cleanName("/a//b/")).toBe("a/b");
    expect(cleanName("../x")).toBeNull();
    expect(cleanName("  ")).toBeNull();
    expect(parentOf("a/b/c.lua")).toBe("a/b");
    expect(parentOf("c.lua")).toBe("");
  });
});

describe("completion lists", () => {
  it("finds the TOML table the cursor is in, ignoring the line being typed", () => {
    const text = 'id = "x"\n[[patches]]\nname = "a"\n[patches.pattern]\nfi';
    expect(tomlTableAt(text, text.length)).toBe("patches.pattern");
    expect(tomlTableAt(text, 3)).toBe("");
    expect(tomlTableAt('[[patches]]\n[patches."anchor"]\n', 31)).toBe("patches.anchor");
  });

  it("offers each table's keys from the published schemas", () => {
    const top = patchFileKeys("").map((s) => s.label);
    expect(top).toContain("patches");
    // `[[patches]]` takes one table per patch type; `[patches.pattern]` takes that type's keys.
    expect(patchFileKeys("patches").map((s) => s.label)).toEqual(expect.arrayContaining(["pattern", "module", "regex", "copy"]));
    expect(patchFileKeys("patches.pattern").map((s) => s.label)).toEqual(expect.arrayContaining(["id", "target", "pattern", "payload"]));
    expect(factionKeys("").length).toBeGreaterThan(0);
    expect(manifestKeys().map((s) => s.label)).toEqual(expect.arrayContaining(["id", "name", "version"]));
    expect(tomlKeysFor("notes.toml", "", 0)).toEqual([]);
    // sounds.toml: sound_lines at the top, a line's keys in [sound_lines.<id>].
    expect(tomlKeysFor("sounds.toml", "", 0).map((s) => s.label)).toEqual(["sound_lines"]);
    const text = "[sound_lines.spotted]\n";
    expect(tomlKeysFor("sounds.toml", text, text.length).map((s) => s.label).sort()).toEqual(["files", "replaces"]);
    expect(tomlKeysFor("qm/extra.toml", "[[patches]]\n[patches.module]\n", 29).map((s) => s.label)).toContain("source");
  });

  it("offers the keys of a table named by the mod, of a list of tables, and of a shared definition", () => {
    const keys = (file: string, header: string) => tomlKeysFor(file, `${header}\n`, header.length + 1).map((s) => s.label);
    expect.soft(keys("qm.toml", "[abilities.fire_by_rank]")).toEqual(expect.arrayContaining(["name", "cooldown"]));
    expect.soft(keys("qm.toml", "[vehicles.sherman]")).toContain("stats");
    expect.soft(keys("qm.toml", '[sprites."art/new.hut"]')).toContain("draw_size");
    expect.soft(keys("qm.toml", "[[explosions]]")).toEqual(expect.arrayContaining(["id", "based_on"]));
    expect.soft(keys("faction.toml", "[[weapons]]")).toEqual(expect.arrayContaining(["tag", "based_on"]));
    expect.soft(keys("faction.toml", "[[vehicles]]")).toContain("reskin");
    expect.soft(keys("structures.toml", '[["art/hut.png".zones]]')).toContain("kind");
    expect.soft(factionKeys("vehicles.sherman").every((s, i, all) => all.findIndex((x) => x.label === s.label) === i)).toBe(true);
  });

  it("offers QuarterMaster's Lua API, the game's names and keywords by prefix", () => {
    const symbols: EngineSymbol[] = [
      { name: "spawnUnit", kind: "function", signature: "function(kind, x)", file: "includes/units.lua", line: 4 },
      { name: "Squad", kind: "table", signature: "", file: "includes/squad.lua", line: 1 },
    ];
    expect(luaNames(symbols, "QM.Me").map((s) => s.label)).toEqual(["QM.Menu"]);
    const spawn = luaNames(symbols, "spa")[0];
    expect(spawn).toMatchObject({ label: "spawnUnit", detail: "(kind, x)", kind: "function" });
    expect(spawn.info).toContain("includes/units.lua line 4");
    expect(luaNames(symbols, "squ")[0]).toMatchObject({ label: "Squad", detail: "table", kind: "variable" });
    expect(luaNames(symbols, "ret").map((s) => s.label)).toContain("return");
  });
});

describe("completion sources", () => {
  const run = (path: string, doc: string, explicit = false) => {
    const source = completionFor(path, () => [{ name: "spawnUnit", kind: "function", signature: "function()", file: "a.lua", line: 1 }]);
    if (!source) return undefined;
    const state = EditorState.create({ doc });
    return source(new CompletionContext(state, doc.length, explicit));
  };

  it("completes Lua names but not in comments or strings", async () => {
    const r = await run("includes/a.lua", "local x = spa");
    expect(r && r.options.map((o) => o.label)).toContain("spawnUnit");
    expect(await run("includes/a.lua", "-- spa")).toBeNull();
    expect(await run("includes/a.lua", 'print("spa')).toBeNull();
  });

  it("completes TOML keys at the start of a line in patch files, with ` = ` after", async () => {
    const r = await run("qm.toml", "[[patches]]\n[patches.pattern]\nta");
    const target = r?.options.find((o) => o.label === "target");
    expect(target?.apply).toBe("target = ");
    expect(await run("qm.toml", '[[patches]]\n[patches.pattern]\nname = "ta')).toBeNull();
    expect(run("other.toml", "ta")).toBeUndefined();
  });

  it("completes the keys of structures.toml and sounds.toml", async () => {
    const labels = async (path: string, doc: string) => (await run(path, doc))?.options.map((o) => o.label);
    expect.soft(await labels("structures.toml", "[church]\nzo")).toContain("zones");
    expect.soft(await labels("structures.toml", "[[church.zones]]\nki")).toContain("kind");
    expect.soft(await labels("sounds.toml", "[sound_lines.spotted]\nfi")).toContain("files");
  });

  it("completes manifest keys in a quoted key of mod.json", async () => {
    const r = await run("mod.json", '{\n  "na');
    expect(r?.from).toBe(5);
    expect(r?.options.map((o) => o.label)).toContain("name");
    expect(await run("mod.json", '{\n  "id": "na')).toBeNull();
    expect(run("README.md", "x")).toBeUndefined();
  });
});
