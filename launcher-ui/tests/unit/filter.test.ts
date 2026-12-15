import { describe, expect, it } from "vitest";
import type { ModSummary } from "../../src/lib/bindings";
import { mod as baseMod } from "./helpers";
import { filterRows, type FilterChip } from "../../src/lib/modlist/filter";
import { rowKey, type OrderRow } from "../../src/lib/modlist/order";
import type { ModStatus } from "../../src/lib/modlist/status";

const mod = (id: string, name: string, enabled: boolean) => baseMod(id, { name, enabled });

const mods = new Map<string, ModSummary>([
  ["alpha", mod("alpha", "Alpha Tweaks", true)],
  ["beta", mod("beta", "Beta Pack", false)],
  ["gamma", mod("gamma", "Gamma Fix", true)],
]);

const st = (conflicts: number, updateAvailable: boolean): ModStatus => ({
  patches: 0,
  broken: 0,
  conflicts,
  updateAvailable,
});
const status = new Map<string, ModStatus>([
  ["alpha", st(2, false)],
  ["beta", st(0, true)],
  ["gamma", st(1, true)],
]);

const rows: OrderRow[] = [
  { kind: "mod", id: "alpha" },
  { kind: "separator", sep: { id: "s1", title: "Section", color: "#fff", insert_before_mod_id: "beta" } },
  { kind: "mod", id: "beta" },
  { kind: "mod", id: "gamma" },
];

const run = (text: string, ...chips: FilterChip[]) =>
  filterRows(rows, mods, status, text, new Set(chips)).map(rowKey);

describe("filterRows", () => {
  it("matches name and id case-insensitively and keeps separators", () => {
    expect(run("PACK")).toEqual(["sep:s1", "beta"]);
    expect(run("gamma")).toEqual(["sep:s1", "gamma"]);
  });

  it("applies a single chip", () => {
    expect(run("", "enabled")).toEqual(["alpha", "sep:s1", "gamma"]);
    expect(run("", "disabled")).toEqual(["sep:s1", "beta"]);
    expect(run("", "conflicts")).toEqual(["alpha", "sep:s1", "gamma"]);
    expect(run("", "updates")).toEqual(["sep:s1", "beta", "gamma"]);
  });

  it("ANDs chips together and with text", () => {
    expect(run("", "enabled", "updates")).toEqual(["sep:s1", "gamma"]);
    expect(run("", "enabled", "disabled")).toEqual(["sep:s1"]);
    expect(run("alpha", "enabled", "conflicts")).toEqual(["alpha", "sep:s1"]);
    expect(run("beta", "enabled")).toEqual(["sep:s1"]);
  });
});
