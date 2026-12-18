import { describe, expect, it } from "vitest";
import type { Patch, PatchDetail, RegexPatch } from "../../src/lib/bindings";
import { movesByCopy, previewGlue, readsCapture, rungPosition, usesCapture } from "../../src/lib/patches/fixes";

function detail(definition: Patch): PatchDetail {
  return {
    patch_id: "a:1", name: "Radar", mod_id: "a", source_file: "", priority: 40, definition,
    positions: [], declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [],
    disabled: false, replaces_patch_id: null,
  };
}

function regex(over: Partial<RegexPatch> = {}): RegexPatch {
  return {
    target: "main.lua", pattern: "(mark)\\(\\)", position: "after", root_capture: null, payload: "hook()\n",
    id: "a:1", name: "Radar", priority: null, ...over,
  };
}

describe("adjusted copies", () => {
  it("a new copy runs as its base mod, matches exactly and keeps the base's times", () => {
    const a = detail({ pattern: { pattern: "mark()", position: "after", target: "main.lua", payload: "x()", times: 3, id: "a:1", name: "Radar", priority: null } });
    const g = previewGlue(a, "other()", "before");
    expect(g).toMatchObject({ run_as: "base", exact: true, replaces_patch_id: "a:1", priority: 40 });
    expect(g?.patch).toMatchObject({ pattern: { pattern: "other()", position: "before", payload: "x()", times: 3, id: null, name: null } });

    // No `times` on the base: the service fills in its place count.
    const b = detail({ pattern: { pattern: "mark()", position: "after", target: "main.lua", payload: "x()", id: "a:1", name: "Radar", priority: null } });
    expect(previewGlue(b, "other()", "after")?.patch).toMatchObject({ pattern: { times: null } });
  });

  it("a new copy names its base's mod, as glue_patch_create does", () => {
    const a = detail({ pattern: { pattern: "mark()", position: "after", target: "main.lua", payload: "x()", id: "a:1", name: "Radar", priority: null } });
    expect(previewGlue(a, "other()", "after")).toMatchObject({ name: "Adjusted copy of Radar", base_mod_id: "a" });
  });

  it("a copy of a copy keeps the older copy's name and base mod, and takes the first base's places", () => {
    const older: PatchDetail = {
      ...detail({ pattern: { pattern: "mark()", position: "after", target: "main.lua", payload: "x()", times: 1, id: "glue:a:1", name: "Adjusted copy of Radar", priority: null } }),
      patch_id: "glue:a:1", name: "Adjusted copy of Radar", mod_id: "qm_glue", replaces_patch_id: "a:1", base_mod_id: "a",
    };
    const g = previewGlue(older, "other()", "before");
    expect(g).toMatchObject({ name: "Adjusted copy of Radar", base_mod_id: "a", replaces_patch_id: "glue:a:1", run_as: "base", exact: true });
    // The service fills in the first copy's base's place count, as the real copy has it.
    expect(g?.patch).toMatchObject({ pattern: { pattern: "other()", position: "before", payload: "x()", times: null } });
    // An old copy that names no base mod: none here either.
    expect(previewGlue({ ...older, base_mod_id: null }, "other()", "before")?.base_mod_id).toBeUndefined();
  });

  it("a regex that reads its match is not copied and moves by a rung", () => {
    for (const over of [{ payload: "$1_hook()" }, { payload: "${name}()" }, { line_prepend: "$1" }, { root_capture: "1" }]) {
      const a = detail({ regex: regex(over) });
      expect(readsCapture(regex(over))).toBe(true);
      expect(previewGlue(a, "other()", "after")).toBeNull();
      expect(movesByCopy(a)).toBe(false);
    }
    // `$$` is a plain `$`.
    expect(usesCapture("cost = $$5")).toBe(false);
    expect(usesCapture("$$$1")).toBe(true);
  });

  it("a regex that replaces text or inserts inside a line is not copied", () => {
    for (const over of [{ position: "at" as const }, { payload: "hook()" }]) {
      const a = detail({ regex: regex(over) });
      expect(previewGlue(a, "other()", "after")).toBeNull();
      expect(movesByCopy(a)).toBe(false);
    }
  });

  it("a regex that reads no capture is copied with the text it inserts", () => {
    const a = detail({ regex: regex({ payload: "a = $$\nb()\n", line_prepend: "  ", times: 2 }) });
    expect(movesByCopy(a)).toBe(true);
    const g = previewGlue(a, "other()", "after");
    expect(g?.patch).toMatchObject({ pattern: { pattern: "other()", payload: "  a = $\n  b()\n", times: 2, match_indent: true } });
  });

  it("a rung on a regex takes the regex's own position", () => {
    expect(rungPosition(detail({ regex: regex({ position: "before" }) }), "after")).toBe("before");
    const p = detail({ pattern: { pattern: "x", position: "after", target: "main.lua", payload: "y", id: "a:1", name: "Radar", priority: null } });
    expect(rungPosition(p, "before")).toBe("before");
  });
});
