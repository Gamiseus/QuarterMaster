import { describe, expect, it } from "vitest";
import type { LoadOrderResolution, ModProfile, ProfileSeparator } from "../../src/lib/bindings";
import { mod as baseMod } from "./helpers";
import {
  buildOrder,
  moveRows,
  movedBySolver,
  rowKey,
  toLoadOrderUpdate,
  type OrderRow,
} from "../../src/lib/modlist/order";

const mod = (id: string, load_priority: number, enabled = true) =>
  baseMod(id, { load_priority, enabled });

function profile(extra: Partial<ModProfile> = {}): ModProfile {
  return {
    id: "p",
    name: "P",
    created_at: "",
    updated_at: "",
    enabled_mods: [],
    ...extra,
  } as ModProfile;
}

function sep(id: string, before: string | null): ProfileSeparator {
  return { id, title: id, color: "#fff", insert_before_mod_id: before };
}

const m = (id: string): OrderRow => ({ kind: "mod", id });
const s = (id: string, before: string | null = null): OrderRow => ({
  kind: "separator",
  sep: sep(id, before),
});
const keys = (rows: OrderRow[]) => rows.map(rowKey);

describe("buildOrder", () => {
  it("order_defaults_to_manifest_priority", () => {
    const rows = buildOrder([mod("c", 30), mod("a", 10), mod("b", 20)], profile());
    expect(keys(rows)).toEqual(["a", "b", "c"]);
  });

  it("profile priority overrides manifest priority and ties break by id", () => {
    const rows = buildOrder(
      [mod("a", 10), mod("b", 20), mod("c", 20), mod("d", 5)],
      profile({ mod_priorities: { a: 100 } }),
    );
    expect(keys(rows)).toEqual(["d", "b", "c", "a"]);
  });

  it("round-trips through toLoadOrderUpdate", () => {
    const mods = [mod("a", 50), mod("b", 40), mod("c", 30), mod("d", 20)];
    const p = profile({ user_load_after: { b: ["a"] }, locked_mods: ["c"] });
    const rows: OrderRow[] = [
      s("s1", "d"),
      s("s2", "d"),
      m("d"),
      m("c"),
      s("s3", "a"),
      m("a"),
      m("b"),
      s("s4", null),
      s("s5", null),
    ];
    const upd = toLoadOrderUpdate(rows, p);
    expect(buildOrder(mods, { ...p, ...upd })).toEqual(rows);
  });

});

describe("moveRows", () => {

  it("group_move_flows_around_locked", () => {
    const rows = [m("a"), m("B"), m("c"), m("d")];
    const out = moveRows(rows, ["c", "d"], 0, new Set(["B"]));
    expect(keys(out)).toEqual(["c", "B", "d", "a"]);
  });

  it("keeps several locked rows at their absolute indices", () => {
    const rows = [m("L1"), m("a"), m("L2"), m("b"), m("c")];
    const out = moveRows(rows, ["c"], 0, new Set(["L1", "L2"]));
    expect(keys(out)).toEqual(["L1", "c", "L2", "a", "b"]);
  });

  it("keeps a separator that names an uninstalled mod: last, pointing at nothing, across a save", () => {
    const mods = [mod("a", 1), mod("b", 2)];
    const p = profile({ separators: [sep("s1", "a"), sep("orphan", "uninstalled")] });
    const rows = buildOrder(mods, p);
    expect(keys(rows)).toEqual(["sep:s1", "a", "b", "sep:orphan"]);
    const upd = toLoadOrderUpdate(rows, p);
    expect(upd.separators).toEqual([sep("s1", "a"), sep("orphan", null)]);
    // Reloading the saved profile gives the same rows, and saving again changes nothing.
    const saved = { ...p, ...upd };
    expect(buildOrder(mods, saved)).toEqual(buildOrder(mods, { ...p, separators: upd.separators }));
    expect(keys(buildOrder(mods, saved))).toEqual(["sep:s1", "a", "b", "sep:orphan"]);
    expect(toLoadOrderUpdate(buildOrder(mods, saved), saved)).toEqual(upd);
  });

});

function resolution(ids: string[]): LoadOrderResolution {
  return {
    ordered_mods: ids.map((mod_id, order_index) => ({
      mod_id,
      name: mod_id,
      version: "1",
      effective_priority: order_index * 10,
      order_index,
      reasons: [`why ${mod_id}`],
    })),
    diagnostics: [],
    has_cycles: false,
    cycle_paths: [],
    rule_hierarchy: "",
  };
}

describe("resolvedPosition / movedBySolver", () => {
  it("reports nothing when the solver agrees", () => {
    const rows = [m("a"), s("s"), m("b"), m("c")];
    expect(movedBySolver(rows, resolution(["a", "b", "c"])).size).toBe(0);
  });

  it("flags only the displaced mod, not everything it jumped over", () => {
    const rows = [m("a"), m("b"), m("c"), m("d"), m("e")];
    expect(movedBySolver(rows, resolution(["e", "a", "b", "c", "d"]))).toEqual(new Set(["e"]));
  });

});
