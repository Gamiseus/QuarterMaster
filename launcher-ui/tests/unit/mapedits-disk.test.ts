import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

/** The map type in the mod's qm.toml, as JSON text. */
let file = "";

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    engineMapTypeGet: vi.fn((_folder: string, key: string) => ok({ key, json: file, in_file: true })),
    engineMapTypeSave: vi.fn((_folder: string, key: string, json: string) => {
      file = json;
      return ok({ key, message: "Saved.", warnings: [] });
    }),
  },
}));

import { commands } from "../../src/lib/bindings";
import { mapEdits } from "../../src/lib/stores/mapedits.svelte";

const changed = () => mapEdits.handle({ type: "workspace_changed", folder: "Mod", path: "qm.toml" } as never);
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("a map type changed in qm.toml outside the Maps view", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    mapEdits.reset();
    file = '{"trees":4,"name":"Alleys"}';
    await mapEdits.open("Mod", "alleys");
  });

  it("is read again when nothing is unsaved", async () => {
    const rev = mapEdits.readRev;
    file = '{"trees":9,"name":"Alleys"}';
    changed();
    await settle();
    expect(mapEdits.doc).toEqual({ trees: 9, name: "Alleys" });
    expect(mapEdits.dirty).toBe(false);
    expect(mapEdits.readRev).toBe(rev + 1);
  });

  it("is asked about when there are edits, and Save does not write over it", async () => {
    mapEdits.set(["rocks"], 2);
    file = '{"trees":9,"name":"Alleys"}';
    changed();
    await settle();
    expect(mapEdits.changedOnDisk).toBe(true);
    expect(mapEdits.doc).toEqual({ trees: 4, name: "Alleys", rocks: 2 });
    expect(await mapEdits.save()).toBe(false);
    expect(commands.engineMapTypeSave).not.toHaveBeenCalled();
    // Keep mine.
    expect(await mapEdits.save(true)).toBe(true);
    expect(JSON.parse(file)).toEqual({ trees: 4, name: "Alleys", rocks: 2 });
    expect(mapEdits.changedOnDisk).toBe(false);
    // Reload.
    mapEdits.set(["rocks"], 5);
    file = '{"trees":1}';
    changed();
    await settle();
    await mapEdits.reload();
    expect(mapEdits.doc).toEqual({ trees: 1 });
    expect(mapEdits.dirty || mapEdits.changedOnDisk).toBe(false);
  });

  it("is noticed at Save, and a change elsewhere in the file is not one", async () => {
    mapEdits.set(["rocks"], 2);
    // The same map type, its keys in another order.
    file = '{"name":"Alleys","trees":4}';
    changed();
    await settle();
    expect(mapEdits.changedOnDisk).toBe(false);
    file = '{"name":"Alleys","trees":5}';
    expect(await mapEdits.save()).toBe(false);
    expect(mapEdits.changedOnDisk).toBe(true);
  });
});
