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

  it("enable_keeps_positions", () => {
    const p = profile({ mod_priorities: { b: 5 }, separators: [sep("s1", "c")] });
    const before = buildOrder([mod("a", 10), mod("b", 20, false), mod("c", 30)], p);
    const after = buildOrder([mod("a", 10), mod("b", 20, true), mod("c", 30)], p);
    expect(after).toEqual(before);
    expect(keys(before)).toEqual(["b", "a", "sep:s1", "c"]);
  });

  it("inserts a separator before its target mod", () => {
    const rows = buildOrder(
      [mod("a", 1), mod("b", 2)],
      profile({ separators: [sep("s1", "b")] }),
    );
    expect(keys(rows)).toEqual(["a", "sep:s1", "b"]);
  });

  it("keeps array order for two separators on one target", () => {
    const rows = buildOrder(
      [mod("a", 1), mod("b", 2)],
      profile({ separators: [sep("s2", "b"), sep("s1", "b")] }),
    );
    expect(keys(rows)).toEqual(["a", "sep:s2", "sep:s1", "b"]);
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

  it("orphan_separator_goes_last", () => {
    const rows = buildOrder(
      [mod("a", 1), mod("b", 2)],
      profile({
        separators: [sep("gone", "missing"), sep("end", null), sep("s1", "a")],
      }),
    );
    expect(keys(rows)).toEqual(["sep:s1", "a", "b", "sep:gone", "sep:end"]);
  });
});

describe("moveRows", () => {
  const none = new Set<string>();

  it("moves a block to an index in the list without it, keeping relative order", () => {
    const rows = [m("a"), m("b"), m("c"), m("d")];
    expect(keys(moveRows(rows, ["d", "b"], 1, none))).toEqual(["a", "b", "d", "c"]);
    expect(keys(moveRows(rows, ["a"], 3, none))).toEqual(["b", "c", "d", "a"]);
  });

  it("clamps toIndex", () => {
    const rows = [m("a"), m("b"), m("c")];
    expect(keys(moveRows(rows, ["a"], 99, none))).toEqual(["b", "c", "a"]);
    expect(keys(moveRows(rows, ["c"], -5, none))).toEqual(["c", "a", "b"]);
  });

  it("moves separators selected as sep:<id>", () => {
    const rows = [m("a"), s("s1"), m("b")];
    expect(keys(moveRows(rows, ["sep:s1"], 0, none))).toEqual(["sep:s1", "a", "b"]);
  });

  it("group_move_flows_around_locked", () => {
    const rows = [m("a"), m("B"), m("c"), m("d")];
    const out = moveRows(rows, ["c", "d"], 0, new Set(["B"]));
    expect(keys(out)).toEqual(["c", "B", "d", "a"]);
  });

  it("ignores a locked id in the selection", () => {
    const rows = [m("a"), m("B"), m("c")];
    const out = moveRows(rows, ["B", "c"], 0, new Set(["B"]));
    expect(keys(out)).toEqual(["c", "B", "a"]);
    expect(keys(moveRows(rows, ["B"], 0, new Set(["B"])))).toEqual(["a", "B", "c"]);
  });

  it("keeps several locked rows at their absolute indices", () => {
    const rows = [m("L1"), m("a"), m("L2"), m("b"), m("c")];
    const out = moveRows(rows, ["c"], 0, new Set(["L1", "L2"]));
    expect(keys(out)).toEqual(["L1", "c", "L2", "a", "b"]);
  });

  it("toIndex beyond the end with a trailing locked row keeps it last", () => {
    const rows = [m("a"), m("b"), m("c"), m("L")];
    expect(keys(moveRows(rows, ["a"], 99, new Set(["L"])))).toEqual(["b", "c", "a", "L"]);
  });

  it("returns an unchanged copy when every row is locked", () => {
    const rows = [m("A"), m("B")];
    const out = moveRows(rows, ["A", "B"], 1, new Set(["A", "B"]));
    expect(out).toEqual(rows);
    expect(out).not.toBe(rows);
  });

  it("selecting the whole list leaves the order unchanged", () => {
    const rows = [m("a"), s("s1"), m("b")];
    expect(keys(moveRows(rows, ["a", "sep:s1", "b"], 2, none))).toEqual(["a", "sep:s1", "b"]);
  });

  it("treats duplicate ids in the selection as one and uses list order", () => {
    const rows = [m("a"), m("b"), m("c"), m("d")];
    expect(keys(moveRows(rows, ["c", "c", "a"], 0, none))).toEqual(["a", "c", "b", "d"]);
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

  it("does not mutate its inputs", () => {
    const rows = [m("a"), m("B"), m("c"), m("d")];
    const snapshot = JSON.stringify(rows);
    const selected = ["c", "d"];
    const locked = new Set(["B"]);
    const out = moveRows(rows, selected, 0, locked);
    expect(out).not.toBe(rows);
    expect(JSON.stringify(rows)).toBe(snapshot);
    expect(selected).toEqual(["c", "d"]);
    expect([...locked]).toEqual(["B"]);
  });
});

describe("toLoadOrderUpdate", () => {
  it("to_update_uses_position_times_ten", () => {
    const rows = [m("a"), s("s1", "b"), m("b"), m("c")];
    const upd = toLoadOrderUpdate(rows, profile());
    expect(upd.mod_priorities).toEqual({ a: 10, b: 20, c: 30 });
  });

  it("separator_rewritten_to_next_mod", () => {
    const rows = [s("top", "zzz"), m("a"), s("mid", null), m("b"), s("end", "a")];
    const upd = toLoadOrderUpdate(rows, profile());
    expect(upd.separators.map((x) => [x.id, x.insert_before_mod_id])).toEqual([
      ["top", "a"],
      ["mid", "b"],
      ["end", null],
    ]);
  });

  it("copies load-after and locked mods from the profile", () => {
    const p = profile({ user_load_after: { b: ["a"] }, locked_mods: ["a"] });
    const upd = toLoadOrderUpdate([m("a"), m("b")], p);
    expect(upd.user_load_after).toEqual({ b: ["a"] });
    expect(upd.locked_mods).toEqual(["a"]);
    expect(upd.user_load_after.b).not.toBe(p.user_load_after?.b);
    expect(upd.locked_mods).not.toBe(p.locked_mods);
  });

  it("does not mutate its inputs", () => {
    const rows = [s("s1", "b"), m("a"), m("b")];
    const p = profile({
      user_load_after: { b: ["a"] },
      locked_mods: ["a"],
      separators: [sep("s1", "b")],
    });
    const rowsSnap = JSON.stringify(rows);
    const profSnap = JSON.stringify(p);
    const upd = toLoadOrderUpdate(rows, p);
    expect(JSON.stringify(rows)).toBe(rowsSnap);
    expect(JSON.stringify(p)).toBe(profSnap);
    expect(upd.separators[0]).not.toBe((rows[0] as { sep: ProfileSeparator }).sep);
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

  it("ignores disabled mods (absent from the resolution)", () => {
    const rows = [m("a"), m("off"), m("b")];
    expect(movedBySolver(rows, resolution(["a", "b"])).size).toBe(0);
  });

  it("flags only the displaced mod, not everything it jumped over", () => {
    const rows = [m("a"), m("b"), m("c"), m("d"), m("e")];
    expect(movedBySolver(rows, resolution(["e", "a", "b", "c", "d"]))).toEqual(new Set(["e"]));
  });

  it("flags exactly one mod of a swapped pair, deterministically", () => {
    const rows = [m("a"), m("b"), m("c")];
    const first = movedBySolver(rows, resolution(["b", "a", "c"]));
    expect(first.size).toBe(1);
    expect(movedBySolver(rows, resolution(["b", "a", "c"]))).toEqual(first);
    expect(first).toEqual(new Set(["a"]));
  });
});
