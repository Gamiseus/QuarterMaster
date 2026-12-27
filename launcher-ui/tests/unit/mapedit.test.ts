import { describe, expect, it } from "vitest";
import {
  History,
  unsetAt,
  fieldsOf,
  getAt,
  setAt,
  type Obj,
} from "../../src/lib/engine/mapedit";
import { mapEdits } from "../../src/lib/stores/mapedits.svelte";

describe("map editor", () => {
  it("edits by path, copying along it and taking keys away", () => {
    const a: Obj = { groups: { pines: { count: 3, members: [{ tree: 9 }] } } };
    const b = setAt(a, ["groups", "pines", "count"], 5);
    expect(getAt(b, ["groups", "pines", "count"])).toBe(5);
    expect(getAt(a, ["groups", "pines", "count"])).toBe(3);
    const c = setAt(b, ["groups", "pines", "members", 1], { rock: 2 });
    expect(getAt(c, ["groups", "pines", "members", 1, "rock"])).toBe(2);
    const d = setAt(c, ["groups", "pines", "count"], undefined);
    expect("count" in (getAt(d, ["groups", "pines"]) as Obj)).toBe(false);
    const e = setAt(d, ["groups", "pines", "members", 0], undefined);
    expect((getAt(e, ["groups", "pines", "members"]) as unknown[]).length).toBe(1);
  });

  it("undoes and redoes", () => {
    const h = new History();
    let now: Obj = { count: 1 };
    h.push(now);
    now = { count: 2 };
    h.push(now);
    now = { count: 3 };
    now = h.undo(now) ?? now;
    expect(now.count).toBe(2);
    now = h.undo(now) ?? now;
    expect(now.count).toBe(1);
    expect(h.undoSize).toBe(0);
    now = h.redo(now) ?? now;
    expect(now.count).toBe(2);
    h.push(now);
    expect(h.redoSize).toBe(0);
  });

  it("reads a schema object's fields", () => {
    const defs = { map_state: { type: "object", description: "As a blast left it.", properties: { destroyed: { type: "number", minimum: 0, maximum: 100 } } } };
    const obj = {
      properties: {
        count: { type: "integer", minimum: 0, description: "How many." },
        falloff: { enum: ["smooth", "linear"] },
        state: { $ref: "#/definitions/map_state" },
        buffs: { type: "array", items: { type: "string" } },
        overlap: { oneOf: [{ type: "boolean" }] },
      },
    };
    const f = fieldsOf(obj, defs);
    expect(f.map((x) => x.kind)).toEqual(["integer", "enum", "object", "strings", "variants"]);
    expect(f[4].choices).toEqual([true, false]);
    expect(f[0]).toMatchObject({ min: 0, help: "How many." });
    expect(f[2].help).toBe("As a blast left it.");
    expect(f[2].fields?.[0]).toMatchObject({ key: "destroyed", max: 100 });
  });

  it("takes away a reset key and the tables it leaves empty, not the group", () => {
    const a: Obj = { groups: { t: { clumps: { count: 3 }, area: { from: 900, top: 100 } } } };
    const b = unsetAt(a, ["groups", "t", "clumps", "count"], 2);
    expect(getAt(b, ["groups", "t", "clumps"])).toBeUndefined();
    expect(getAt(b, ["groups", "t"])).toEqual({ area: { from: 900, top: 100 } });
    const c = unsetAt(b, ["groups", "t", "area", "from"], 2);
    expect(getAt(c, ["groups", "t", "area"])).toEqual({ top: 100 });
    // The panel's own object stays, empty or not.
    const d = unsetAt(unsetAt(c, ["groups", "t", "area", "top"], 2), ["groups", "t", "x"], 2);
    expect(getAt(d, ["groups", "t"])).toEqual({});
  });

  it("renames a group with everything that names it, as one step", () => {
    const rules = (name: string): Obj => ({
      near: [{ group: name, weight: 5 }, { group: "roads", weight: 1 }],
      along: { group: name },
      line: { around: name, joins: ["x", name] },
      span_start: name,
      span_end: 40,
      shape: { kind: "band", group: name },
      rotation: { face: name },
      state: { rubble: { group: name } },
      members: [{ id: "trees", object: "trees", on_destroyed: { spawn: name }, state: { rubble: { group: name } } }],
    });
    const doc = (name: string): Obj => ({ name: "trees", groups: { [name]: { count: 1 }, b: { ...rules(name), children: { c: rules(name) } } }, fixed: [{ group: name, x: 1, y: 2 }, { object: "trees", x: 3, y: 4 }] });
    mapEdits.doc = doc("trees");
    mapEdits.sel = ["groups", "trees"];
    expect(mapEdits.renameGroup("pines")).toBeNull();
    expect(mapEdits.doc).toEqual(doc("pines"));
    mapEdits.undo();
    expect(mapEdits.doc).toEqual(doc("trees"));
  });
});
