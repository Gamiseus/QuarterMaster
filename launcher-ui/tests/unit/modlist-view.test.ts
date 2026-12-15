import { describe, expect, it } from "vitest";
import tokens from "../../src/styles/tokens.css?raw";
import { moveRows, rowKey, type OrderRow } from "../../src/lib/modlist/order";
import { collapseRows, dropTarget, SEP_HEX, sectionCounts, sepColorIndex, stepTarget } from "../../src/lib/modlist/view";

const m = (id: string): OrderRow => ({ kind: "mod", id });
const s = (id: string, collapsed = false): OrderRow => ({
  kind: "separator",
  sep: { id, title: id, color: "sep-1", insert_before_mod_id: null, collapsed },
});
const keys = (rows: OrderRow[]) => rows.map(rowKey);

describe("separator colors", () => {
  it("SEP_HEX matches the tokens", () => {
    SEP_HEX.forEach((hex, i) => expect(tokens).toMatch(new RegExp(String.raw`--qm-sep-${i + 1}\s*:\s*${hex}\s*;`)));
  });

  it("maps sep-N directly and other values to the nearest kit color", () => {
    expect(sepColorIndex("sep-4")).toBe(4);
    expect(sepColorIndex("#d97706")).toBe(3);
    expect(sepColorIndex("#d4a742")).toBe(1);
    expect(sepColorIndex("#5b7a8d")).toBe(4);
    expect(sepColorIndex("#fff")).toBe(5);
    expect(sepColorIndex("teal")).toBe(1);
  });
});

describe("collapseRows", () => {
  it("hides mods under a collapsed separator until the next separator", () => {
    const rows = [m("a"), s("x", true), m("b"), m("c"), s("y"), m("d")];
    expect(keys(collapseRows(rows))).toEqual(["a", "sep:x", "sep:y", "d"]);
    expect(keys(collapseRows(rows, new Set(["c"])))).toEqual(["a", "sep:x", "c", "sep:y", "d"]);
    expect([...sectionCounts(rows)]).toEqual([["x", 2], ["y", 1]]);
  });
});

describe("stepTarget", () => {
  const rows = [m("a"), m("b"), m("c"), m("d")];
  const all = keys(rows);

  it("returns null at the edges", () => {
    expect(stepTarget(rows, ["d"], all, 1, new Set())).toBeNull();
    expect(stepTarget(rows, ["a"], all, -1, new Set())).toBeNull();
  });

  it("steps over locked mods so they keep their index", () => {
    const locked = new Set(["b"]);
    const to = stepTarget(rows, ["a"], all, 1, locked)!;
    expect(keys(moveRows(rows, ["a"], to, locked))).toEqual(["c", "b", "a", "d"]);
  });

  it("steps relative to visible rows when some are hidden", () => {
    const to = stepTarget(rows, ["a"], ["a", "c", "d"], 1, new Set())!;
    expect(keys(moveRows(rows, ["a"], to, new Set()))).toEqual(["b", "c", "a", "d"]);
  });
});

describe("dropTarget", () => {
  const rows = [m("a"), m("b"), m("c"), m("d")];

  it("places a single dragged row where it was dropped", () => {
    const to = dropTarget(rows, ["a"], ["b", "c", "a", "d"], "a", new Set());
    expect(keys(moveRows(rows, ["a"], to, new Set()))).toEqual(["b", "c", "a", "d"]);
    const top = dropTarget(rows, ["d"], ["d", "a", "b", "c"], "d", new Set());
    expect(keys(moveRows(rows, ["d"], top, new Set()))).toEqual(["d", "a", "b", "c"]);
  });

  it("moves the whole selection to the drop point", () => {
    const to = dropTarget(rows, ["a", "b"], ["b", "c", "d", "a"], "a", new Set());
    expect(keys(moveRows(rows, ["a", "b"], to, new Set()))).toEqual(["c", "d", "a", "b"]);
  });
});
