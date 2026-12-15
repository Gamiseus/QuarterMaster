import { beforeEach, describe, expect, it } from "vitest";
import type { ModProfile, StackMode } from "../../src/lib/bindings";
import { profileDocs } from "../../src/lib/mock/fixtures";
import { fileDiffFor, stackSlot, stackSlotRuled, stacksFor } from "../../src/lib/mock/patchworld";
import { log, state } from "../../src/lib/mock/state";

beforeEach(() => {
  state.init = {};
  log.fixes.length = 0;
  log.compatExports.length = 0;
});

const profile = (stacking: StackMode | null, over: Partial<ModProfile> = {}): ModProfile => ({ ...profileDocs.default, stacking, ...over });

/** GCore, GMenu, GSE, TO and GDumper after main.lua:16, in application order. */
const DEPS: Record<string, string[]> = {
  gcore: [],
  gmenu: ["gcore"],
  gse: ["gcore", "gmenu"],
  to: ["gcore", "gmenu"],
  gdumper: ["gcore", "gmenu"],
};
const dependsOn = (a: string, b: string) => DEPS[a]?.includes(b) ?? false;

function stackAll(mode: StackMode, side: "after" | "before", order: string[]): string[] {
  const chain: string[] = [];
  for (const m of order) chain.splice(stackSlot(mode, side, m, chain, dependsOn).slot, 0, m);
  return chain;
}

describe("mock slot rule (mirrors qm-core stack.rs)", () => {
  const order = ["gcore", "gmenu", "gse", "to", "gdumper"];

  it("reproduces the worked example in every mode", () => {
    expect(stackAll("dependencies", "after", order)).toEqual(["gcore", "gmenu", "gdumper", "to", "gse"]);
    expect(stackAll("legacy", "after", order)).toEqual(["gdumper", "to", "gse", "gmenu", "gcore"]);
    expect(stackAll("load_order", "after", order)).toEqual(order);
  });

  it("gives the reason of the item that set the bound", () => {
    expect(stackSlot("dependencies", "after", "to", ["gcore", "gmenu", "gse"], dependsOn)).toEqual({
      slot: 2, legacy: 0, reason: { kind: "below", item: 1 },
    });
    // Before a line: a priority inversion puts the dependency above its dependent.
    expect(stackSlot("dependencies", "before", "gcore", ["to"], dependsOn)).toEqual({ slot: 0, legacy: 1, reason: { kind: "above", item: 0 } });
    // Same-mod items keep the older order.
    expect(stackSlot("load_order", "after", "gcore", ["gcore"], dependsOn).slot).toBe(0);
  });
});

describe("mock shared lines", () => {
  it("stacks the main.lua initGame line by mode", () => {
    const mods = (mode: StackMode | null) => stacksFor(profile(mode), "main.lua")[0]?.blocks.map((b) => b.mod_id);
    expect(mods("dependencies")).toEqual(["gcore", "ai-tweaks", "vehicle-pack"]);
    expect(mods("legacy")).toEqual(["ai-tweaks", "vehicle-pack", "gcore"]);
    expect(mods("load_order")).toEqual(["gcore", "vehicle-pack", "ai-tweaks"]);
    // A profile with no mode keeps the older order.
    expect(mods(null)).toEqual(["ai-tweaks", "vehicle-pack", "gcore"]);
  });

  it("keeps the code next to the line it hangs on", () => {
    const text = (mode: StackMode) => fileDiffFor("main.lua", profile(mode))?.result.attributed_lines.map((l) => l.text).filter((t) => !t.startsWith("-- main"));
    expect(text("dependencies")).toEqual(["function love.load()", "  initGame()", "  gcore.init()", "  gcore.hooks()", "  aiTweaks.setup()", "  vehicles.load()"]);
    expect(text("legacy")).toEqual(["function love.load()", "  initGame()", "  aiTweaks.setup()", "  vehicles.load()", "  gcore.init()", "  gcore.hooks()"]);
  });

});

describe("mock stack rules (mirrors stack_slot_with)", () => {
  it("below, above, rule over dependency, and the stronger of two contradicting rules", () => {
    // Below: the rule puts TO below GSE (item 2), past where dependencies put it.
    expect(stackSlotRuled("dependencies", "after", "to", ["gcore", "gmenu", "gse"], dependsOn, [{ item: 2, below: true, rank: 0 }])).toEqual({
      slot: { slot: 3, legacy: 0, reason: { kind: "rule", item: 0 } }, overridden: [],
    });
    // Above: a rule beats the dependency guard (GDumper above GMenu, which it depends on).
    expect(stackSlotRuled("dependencies", "after", "gdumper", ["gcore", "gmenu", "to"], dependsOn, [{ item: 1, below: false, rank: 0 }])).toEqual({
      slot: { slot: 1, legacy: 0, reason: { kind: "rule", item: 0 } }, overridden: [],
    });
    // A held rule that moves nothing still names the reason, in Legacy too.
    expect(stackSlotRuled("legacy", "after", "to", ["gcore", "gmenu"], dependsOn, [{ item: 0, below: false, rank: 0 }]).slot).toEqual({
      slot: 0, legacy: 0, reason: { kind: "rule", item: 0 },
    });
    // In Legacy a rule moves the block.
    expect(stackSlotRuled("legacy", "after", "to", ["gcore", "gmenu"], dependsOn, [{ item: 1, below: true, rank: 0 }]).slot.slot).toBe(2);
    // Two that cannot both hold: the profile rule (rank 0) stays, the compat one is overridden.
    expect(
      stackSlotRuled("legacy", "after", "to", ["gcore", "gmenu"], dependsOn, [
        { item: 1, below: true, rank: 1 },
        { item: 0, below: false, rank: 0 },
      ]),
    ).toEqual({ slot: { slot: 0, legacy: 0, reason: { kind: "rule", item: 1 } }, overridden: [0] });
    // No rules: the slot rule as before.
    expect(stackSlotRuled("dependencies", "after", "to", ["gcore", "gmenu", "gse"], dependsOn, []).slot).toEqual(
      stackSlot("dependencies", "after", "to", ["gcore", "gmenu", "gse"], dependsOn),
    );
  });
});
