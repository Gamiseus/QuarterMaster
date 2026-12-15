import { describe, expect, it } from "vitest";
import { fileKind, fileRows, filterFiles, folderPaths, kindCounts } from "../../src/lib/modlist/modfiles";

const files = [
  { path: "assets/sprites/ui/icon.png", size_bytes: 100 },
  { path: "assets/sprites/ui/panel.png", size_bytes: 50 },
  { path: "includes/main.lua", size_bytes: 30 },
  { path: "includes/net/sync.lua", size_bytes: 20 },
  { path: "mod.json", size_bytes: 5 },
  { path: "Readme.md", size_bytes: 7 },
  { path: "tools/pack.bin", size_bytes: 1 },
];

describe("a mod's file tree", () => {
  it("knows a file's kind from its ending", () => {
    expect(fileKind("a/B.LUA")).toBe("code");
    expect(fileKind("a.png")).toBe("image");
    expect(fileKind("a.ogg")).toBe("sound");
    expect(fileKind("qm.toml")).toBe("text");
    expect(fileKind("LICENSE")).toBe("other");
    expect(fileKind("a.b/noext")).toBe("other");
  });

  it("lists every folder once", () => {
    expect(folderPaths(files).sort()).toEqual(["assets", "assets/sprites", "assets/sprites/ui", "includes", "includes/net", "tools"]);
  });

  it("shows closed folders with their totals, then the files beside them", () => {
    const rows = fileRows(files, new Set());
    expect(rows.map((r) => `${r.type}:${r.name}`)).toEqual([
      "folder:assets/sprites/ui",
      "folder:includes",
      "folder:tools",
      "file:mod.json",
      "file:Readme.md",
    ]);
    expect(rows[0]).toMatchObject({ path: "assets/sprites/ui", files: 2, size: 150, open: false, depth: 0 });
    expect(rows[1]).toMatchObject({ files: 2, size: 50 });
  });

  it("an open folder shows what is in it one step in, folders first", () => {
    const rows = fileRows(files, new Set(["includes", "assets/sprites/ui"]));
    expect(rows.map((r) => `${r.depth}:${r.name}`)).toEqual([
      "0:assets/sprites/ui",
      "1:icon.png",
      "1:panel.png",
      "0:includes",
      "1:net",
      "1:main.lua",
      "0:tools",
      "0:mod.json",
      "0:Readme.md",
    ]);
  });

  it("filters by any part of the path, whatever the case", () => {
    expect(filterFiles(files, " SPRITES ").map((r) => r.name)).toEqual(["assets/sprites/ui/icon.png", "assets/sprites/ui/panel.png"]);
    expect(filterFiles(files, "nothing")).toEqual([]);
  });

  it("counts the kinds, most first", () => {
    expect(kindCounts(files)).toEqual([
      { kind: "image", count: 2 },
      { kind: "code", count: 2 },
      { kind: "text", count: 2 },
      { kind: "other", count: 1 },
    ]);
  });
});
