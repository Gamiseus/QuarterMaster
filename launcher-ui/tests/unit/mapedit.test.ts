import { describe, expect, it } from "vitest";
import qmSchema from "../../../schemas/qm.schema.json";
import {
  History,
  acrossCurve,
  allowedBox,
  axisRange,
  defaultOf,
  defaultWordOf,
  pairsOf,
  sharesOf,
  summaryOf,
  asSlot,
  newEntry,
  setsOf,
  slotKind,
  withPiece,
  shownFields,
  exampleOf,
  groupKeyOf,
  labelOf,
  missingOf,
  startOf,
  unsetAt,
  variantOf,
  alongCurve,
  existingPath,
  fieldMatches,
  fieldsOf,
  freeName,
  getAt,
  groupOfSel,
  groupTree,
  kindOf,
  memberLabel,
  memberOf,
  pathOfPiece,
  pinPiece,
  renameKey,
  sectionsOf,
  setAt,
  type Field,
  type Obj,
} from "../../src/lib/engine/mapedit";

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
    expect(h.canUndo).toBe(false);
    now = h.redo(now) ?? now;
    expect(now.count).toBe(2);
    h.push(now);
    expect(h.canRedo).toBe(false);
  });

  it("lists groups in the order they go down", () => {
    const mt: Obj = {
      groups: {
        houses: { along: { group: "street" } },
        street: { span: "along" },
        crates: { near: [{ group: "zz_last" }] },
        zz_last: { priority: 60, children: { stones: {} } },
        holes: { shelling: {} },
      },
    };
    const names = groupTree(mt).map((g) => `${g.depth}:${g.name}`);
    expect(names).toEqual(["0:street", "0:zz_last", "1:stones", "0:crates", "0:houses", "0:holes"]);
    expect(groupTree(mt)[2].path).toEqual(["groups", "zz_last", "children", "stones"]);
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

  it("works the weights' curves as the generator does", () => {
    const flat = acrossCurve({}, 720, 4);
    expect(flat).toEqual([1, 1, 1, 1, 1]);
    const edges = acrossCurve({ edge_weight: 10, falloff: "linear" }, 720, 4);
    expect(edges[0]).toBeCloseTo(10);
    expect(edges[2]).toBeCloseTo(1);
    expect(edges[1]).toBeCloseTo(1 + 0.9 * 10 * 0.5);
    const kept = acrossCurve({ edge_distance: { min: 100 } }, 720, 4);
    expect(kept[0]).toBe(0);
    expect(kept[1]).toBe(1);
    const never = alongCurve({ start_weight: -10, falloff: "linear" }, 1000, 4);
    expect(never[0]).toBe(0);
    expect(never[4]).toBe(1);
    expect(alongCurve({ area: { from: 500 } }, 1000, 4)[1]).toBe(0);
  });

  it("makes a slider's run of changes one undo step", () => {
    const h = new History();
    let now: Obj = { count: 1 };
    for (const [v, at] of [[2, 0], [3, 300], [4, 600]]) {
      h.push(now, "groups/a/count", at);
      now = { count: v };
    }
    // Over a second later: a step of its own.
    h.push(now, "groups/a/count", 2000);
    now = { count: 5 };
    now = h.undo(now) ?? now;
    expect(now.count).toBe(4);
    now = h.undo(now) ?? now;
    expect(now.count).toBe(1);
    expect(h.canUndo).toBe(false);
  });

  it("puts fields under headings, the rest under more, and finds them", () => {
    const f = (key: string, help = ""): Field => ({ key, kind: "integer", help });
    const s = sectionsOf([f("zeta"), f("count"), f("edge_weight"), f("alpha", "How far apart.")], [["placing", ["count", "spacing"]], ["weights", ["edge_weight"]], ["empty", ["nothing"]]]);
    expect(s.map((x) => `${x.id}:${x.fields.map((y) => y.key).join(",")}`)).toEqual(["placing:count", "weights:edge_weight", "more:alpha,zeta"]);
    expect(fieldMatches(f("alpha", "How far apart."), "apart")).toBe(true);
    expect(fieldMatches(f("alpha"), "count")).toBe(false);
    expect(fieldMatches({ key: "area", kind: "object", help: "", fields: [f("from")] }, "from")).toBe(true);
  });

  it("finds a picked piece in the map type, and pins it", () => {
    const mt: Obj = { groups: { yard: { count: 2, members: [{ object: "barn" }, { id: "bale", object: "hayBale" }], children: { hens: { members: [{ object: "crate1" }] } } } } };
    expect(pathOfPiece(mt, { group: "m:t:yard", member: "bale", fixed: null, bx: [0, 0, 1, 1] })).toEqual(["groups", "yard", "members", 1]);
    expect(pathOfPiece(mt, { group: "m:t:yard", member: "1", fixed: null, bx: [0, 0, 1, 1] })).toEqual(["groups", "yard", "members", 0]);
    expect(pathOfPiece(mt, { group: "m:t:yard:hens", member: "9", fixed: null, bx: [0, 0, 1, 1] })).toEqual(["groups", "yard", "children", "hens"]);
    expect(pathOfPiece(mt, { group: "m:t:gone", member: "1", fixed: null, bx: [0, 0, 1, 1] })).toBeNull();
    const pinned = pinPiece(mt, { group: "m:t:yard", member: "bale", fixed: null, bx: [100, 200, 140, 260] });
    expect(pinned?.sel).toEqual(["fixed", 0]);
    expect(getAt(pinned!.doc, ["fixed", 0])).toEqual({ id: "bale", object: "hayBale", x: 120, y: 230 });
    expect(getAt(pinned!.doc, ["groups", "yard", "count"])).toBe(1);
    expect(pinPiece(mt, { group: "m:t:fixed", member: "1", fixed: 0, bx: [0, 0, 1, 1] })).toBeNull();
  });

  it("knows what a selection is, and where it goes when that is gone", () => {
    expect(kindOf([])).toBe("type");
    expect(kindOf(["groups", "a"])).toBe("group");
    expect(kindOf(["groups", "a", "children", "b", "members", 0])).toBe("member");
    expect(kindOf(["fixed", 2])).toBe("fixed");
    expect(groupOfSel(["groups", "a", "members", 3])).toEqual(["groups", "a"]);
    expect(groupOfSel(["fixed", 0])).toBeNull();
    const mt: Obj = { groups: { a: { members: [{ tree: 1 }] } } };
    expect(existingPath(mt, ["groups", "a", "members", 4])).toEqual(["groups", "a"]);
    expect(existingPath(mt, ["groups", "b"])).toEqual([]);
    expect(existingPath(mt, ["fixed", 0])).toEqual([]);
  });

  it("renames a key in its place, and labels members", () => {
    expect(Object.keys(renameKey({ a: 1, b: 2, c: 3 }, "b", "x"))).toEqual(["a", "x", "c"]);
    expect(memberLabel({ id: "gate", object: "barn" }, 0)).toBe("gate");
    expect(memberLabel({ tree: 9 }, 0)).toBe("tree 9");
    expect(memberLabel({ prefab: [{}, {}] }, 0)).toBe("prefab (2)");
    expect(memberLabel({ cover: 10 }, 4)).toBe("5");
  });

  it("makes members from pieces, and free names", () => {
    expect(memberOf("tree", "9")).toEqual({ tree: 9 });
    expect(memberOf("image", "art/a.png")).toEqual({ image: "art/a.png", as: "decal" });
    expect(memberOf("object", "barn")).toEqual({ object: "barn" });
    expect(freeName("group", ["group", "group_2"])).toBe("group_3");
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

  it("reads a key written more than one way, and starts each way from what was there", () => {
    const defs = (qmSchema as { definitions: Record<string, unknown> }).definitions;
    const fields = fieldsOf(defs.map_group as Record<string, unknown>, defs);
    const scale = fields.find((f) => f.key === "scale") as Field;
    expect(scale.kind).toBe("variants");
    expect(scale.variants?.map((v) => v.kind)).toEqual(["number", "object"]);
    expect(variantOf(scale, 1.2)).toBe("v:0");
    expect(variantOf(scale, { average: 1 })).toBe("v:1");
    expect(variantOf(scale, undefined)).toBe("");
    expect(startOf(scale.variants![1], 1)).toEqual({ average: 1, min: 0.8, max: 1.4 });
    expect(startOf(scale.variants![0], { average: 2, min: 1 })).toBe(2);
    const road = fields.find((f) => f.key === "road") as Field;
    expect(road.choices).toEqual([true, false, "dirt", "cobble", "rail"]);
    expect(road.variants).toEqual([]);
    expect(variantOf(road, "cobble")).toBe("c:3");
    const rotation = fields.find((f) => f.key === "rotation") as Field;
    expect(rotation.choices).toEqual(["random"]);
    expect(rotation.variants?.map((v) => v.kind)).toEqual(["number", "object"]);
    expect(missingOf(rotation.variants![1], {})).toEqual(["face"]);
    const overlap = fields.find((f) => f.key === "overlap") as Field;
    expect(overlap.variants?.[0].kind).toBe("kinds");
    expect(overlap.variants?.[0].options).toContain("water");
    const pattern = fields.find((f) => f.key === "pattern") as Field;
    expect(pattern.fields?.find((f) => f.key === "kind")?.required).toBe(true);
    // Every key and sub-key of a group says what it does.
    const silent = fields.flatMap((f) => [f, ...(f.fields ?? [])]).filter((f) => !f.help && !["children", "members"].includes(f.key));
    expect(silent.map((f) => f.key)).toEqual([]);
  });

  it("shows a JSON key's shape, and names keys plainly", () => {
    const defs = (qmSchema as { definitions: Record<string, unknown> }).definitions;
    const group = defs.map_group as { properties: Record<string, Record<string, unknown>> };
    expect(exampleOf(group.properties.near, defs)).toEqual([{ group: "name", weight: 1, range: 1 }]);
    const member = (group.properties.members as { items: Record<string, unknown> }).items as { properties: Record<string, Record<string, unknown>> };
    expect(Object.keys((exampleOf(member.properties.prefab, defs) as Obj[])[0])).toEqual(["object", "dx", "dy"]);
    expect(labelOf("edge_weight")).toBe("Edge weight");
    expect(labelOf("x")).toBe("X");
    expect(defaultOf("Nothing nearer the start than this (600; 0 for a child group).")).toBe(600);
    expect(defaultOf("Its bottom (720, the bottom edge, unless set).")).toBe(720);
    expect(defaultOf("The least (0.8 times the average unless set).")).toBeUndefined();
    // A list's default, named in its help either way round, and only when it is one of its values.
    expect(defaultWordOf("smooth (eased at both ends, the default) or linear.", ["smooth", "linear"])).toBe("smooth");
    expect(defaultWordOf("set against this one (near, the default), centred", ["near", "centre", "far"])).toBe("near");
    expect(defaultWordOf("then shift (along, the default) or skip", ["shift", "skip"])).toBe("shift");
    expect(defaultWordOf("impassable (the default), water", ["water"])).toBeUndefined();
    const fields = fieldsOf(group as unknown as Record<string, unknown>, defs);
    expect(fields.find((f) => f.key === "falloff")?.defWord).toBe("smooth");
    expect(fields.find((f) => f.key === "rotation")?.defWord).toBe("random");
    const shape = (fieldsOf(group as unknown as Record<string, unknown>, defs).find((f) => f.key === "shape") as Field);
    expect(shownFields(shape, { kind: "rect" }).map((f) => f.key)).toEqual(["kind", "x0", "y0", "x1", "y1"]);
    expect(shownFields(shape, undefined).map((f) => f.key)).toEqual(["kind"]);
    // A span's two ends make one row: the area's along and down, a range's min and max.
    const area = fieldsOf(group as unknown as Record<string, unknown>, defs).find((f) => f.key === "area") as Field;
    expect(pairsOf(area.fields ?? []).map((p) => `${p.lo.key}-${p.hi.key}`)).toEqual(["from-to", "top-bottom"]);
    const rect = shownFields(shape, { kind: "rect" });
    expect(pairsOf(rect).map((p) => `${p.lo.key}-${p.hi.key}`)).toEqual(["x0-x1", "y0-y1"]);
    expect(pairsOf(shownFields(shape, { kind: "ellipse" }))).toEqual([]);
    // Each member's share of the picks, by weight (1 unless set; below 0 never).
    expect(sharesOf([{ weight: 3 }, {}, { weight: -2 }])).toEqual([75, 25, 0]);
    expect(sharesOf(undefined)).toEqual([]);
  });

  it("leaves no key of a map type, group, member or placement to be written as JSON", () => {
    const root = qmSchema as unknown as { properties: { map_types: { additionalProperties: Record<string, unknown> } }; definitions: Record<string, unknown> };
    const defs = root.definitions;
    const group = defs.map_group as { properties: { members: { items: Record<string, unknown> } } };
    const json: string[] = [];
    const walk = (fs: Field[], at: string) => {
      for (const f of fs) {
        const here = `${at}.${f.key}`;
        if (f.kind === "other") json.push(here);
        walk(f.fields ?? [], here);
        walk(f.variants ?? [], `${here}~`);
        if (f.item) walk([f.item], here);
      }
    };
    walk(fieldsOf(root.properties.map_types.additionalProperties, defs), "type");
    walk(fieldsOf(group as unknown as Record<string, unknown>, defs), "group");
    walk(fieldsOf(group.properties.members.items, defs), "member");
    expect(json).toEqual([]);
    // A list of tables, names to values, fixed pairs and points each get their own editor.
    const type = fieldsOf(root.properties.map_types.additionalProperties, defs);
    expect(type.find((f) => f.key === "roads")?.kind).toBe("list");
    expect(type.find((f) => f.key === "roads")?.item?.fields?.map((f) => f.key)).toContain("along");
    const g = fieldsOf(group as unknown as Record<string, unknown>, defs);
    expect(g.find((f) => f.key === "by_parent")?.kind).toBe("map");
    const spacing = g.find((f) => f.key === "pattern")?.fields?.find((f) => f.key === "spacing");
    expect(spacing?.variants?.map((v) => [v.kind, v.size])).toEqual([["number", undefined], ["numbers", 2]]);
    expect(g.find((f) => f.key === "shape")?.fields?.find((f) => f.key === "points")?.kind).toBe("points");
    expect(summaryOf({ kind: "cobble", count: 2, along: true, rows: [360] })).toBe("cobble, count 2, along, rows 360");
  });

  it("edits the map type's own lists as entries, and places pieces and groups by hand", () => {
    expect(kindOf(["roads", 0])).toBe("entry");
    expect(groupOfSel(["buildings", 1])).toBeNull();
    expect(newEntry("buildings")).toEqual({ object: "smallHouse", count: 2 });
    // A building joins a buildings entry's list; an object replaces an objects entry's; roads take none.
    expect(withPiece("buildings", { object: "barn", count: 1 }, "object", "church")).toEqual({ object: ["barn", "church"], count: 1 });
    expect(withPiece("buildings", { count: 1 }, "object", "church")).toEqual({ count: 1, object: "church" });
    expect(withPiece("objects", { object: "crate", count: 3 }, "object", "car")).toEqual({ object: "car", count: 3 });
    expect(withPiece("roads", { kind: "dirt" }, "object", "car")).toBeNull();
    // A placement switched to a group's slot and back: the place and what varies it stay.
    const placed = { object: "barn", as: "object", x: 100, y: 200, chance: 50, set: "farm" };
    const slot = asSlot(placed, "houses");
    expect(slot).toEqual({ x: 100, y: 200, chance: 50, set: "farm", group: "houses" });
    expect(slotKind(slot)).toBe("group");
    expect(asSlot(slot, null)).toEqual({ object: "crate", x: 100, y: 200, chance: 50, set: "farm" });
    expect(setsOf({ fixed: [{ set: "farm" }, {}, { set: "gate" }, { set: "farm" }] })).toEqual(["farm", "gate"]);
  });

  it("knows where a group may go, and the map's ranges", () => {
    expect(allowedBox({}, false, 9000)).toEqual([600, 0, 9000, 720]);
    expect(allowedBox({}, true, 9000)).toEqual([0, 0, 9000, 720]);
    expect(allowedBox({ area: { from: 2000, to: 4000, bottom: 100 }, edge_distance: { min: 30 } }, false, 9000)).toEqual([2000, 30, 4000, 100]);
    expect(allowedBox({ keep_start_clear: 0, end_distance: { min: 500 } }, false, 9000)).toEqual([500, 0, 8500, 720]);
    expect(axisRange("area", "to", 9000)).toEqual([0, 9000]);
    expect(axisRange("edge_distance", "min", 9000)).toEqual([0, 360]);
    expect(axisRange("", "count", 9000)).toBeNull();
    expect(groupKeyOf(["groups", "farm", "children", "fence"])).toBe("farm:fence");
  });
});
