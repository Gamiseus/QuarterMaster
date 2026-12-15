import { describe, expect, it } from "vitest";
import type { DiagnosticRunResult } from "../../src/lib/bindings";
import {
  callerLine,
  changeLine,
  globalTraces,
  hookSummary,
  parseNames,
  resultStatus,
  sourceFile,
  suggestedText,
  traceSummary,
} from "../../src/lib/diagnostics/trace";

const names: Record<string, string> = { example_mod: "Example Mod", other_mod: "Other Mod" };
const modName = (id: string) => names[id] ?? id;

const result: DiagnosticRunResult = {
  run_id: "r1",
  started_at: "2026-11-11T10:00:00Z",
  running: false,
  outcome: "clean",
  reported: true,
  watched: { globals: ["loadModSettings", "quiet", "gameOnly"], hooks: ["onDeath"] },
  globals_trace: [
    { name: "loadModSettings", mod_id: "other_mod", patch_id: "other_mod:main_lua:1", source: "@main.lua", line: 3120, value_type: "function", identity: "function: 0x2", seq: 2 },
    { name: "loadModSettings", mod_id: "example_mod", patch_id: "example_mod:main_lua:3", source: "@main.lua", line: 210, value_type: "function", identity: "function: 0x1", seq: 1 },
    { name: "gameOnly", mod_id: "", patch_id: "", source: "@includes/urb_engine.lua", line: 88, value_type: "nil", identity: "nil", seq: 3 },
  ],
  hook_calls: [
    {
      name: "onDeath",
      total: 3,
      missing: false,
      callers: [
        { source: "@includes/urb_engine.lua", line: 42133, calls: 2, patch_id: "example_mod:urb:1", mod_id: "example_mod" },
        { source: '=[qm events "events.lua"]', line: 7, calls: 1, patch_id: null, mod_id: null },
      ],
    },
  ],
};

describe("diagnostic run texts", () => {
  it("splits typed names at commas and spaces, each once", () => {
    expect(parseNames(" loadModSettings, saveModSettings\nloadModSettings ,, Events.fire ")).toEqual([
      "loadModSettings",
      "saveModSettings",
      "Events.fire",
    ]);
    expect(parseNames("  ")).toEqual([]);
  });

  it("starts the fields with the flagged names", () => {
    expect(
      suggestedText({ globals: [{ name: "a", checks: ["redefined_global"] }, { name: "b", checks: [] }], hooks: [{ name: "onDeath", checks: ["double_hook"] }] }),
    ).toEqual({ globals: "a, b", hooks: "onDeath" });
  });

  it("names a chunk as its file", () => {
    expect(sourceFile("@main.lua")).toBe("main.lua");
    expect(sourceFile('=[qm events "events.lua"]')).toBe("events.lua (module events)");
  });

  it("lists each global's changes in order and counts the mods", () => {
    const [settings, quiet, gameOnly] = globalTraces(result);
    expect(settings.changes.map((c) => c.seq)).toEqual([1, 2]);
    expect(settings.mods).toBe(2);
    expect(traceSummary(settings)).toBe("Set 2 times, by 2 mods.");
    expect(changeLine(settings.changes[0], modName)).toBe("Set to a function by Example Mod (patch example_mod:main_lua:3), main.lua line 210.");
    expect(traceSummary(quiet)).toBe("Never set while the game loaded.");
    expect(traceSummary(gameOnly)).toBe("Set once, by the game's own code only.");
    expect(changeLine(gameOnly.changes[0], modName)).toBe("Removed by the game's own code, includes/urb_engine.lua line 88.");
  });

  it("says who calls a watched function", () => {
    const h = result.hook_calls[0];
    expect(hookSummary(h)).toBe("Called 3 times from 2 places.");
    expect(callerLine(h.callers![0], modName)).toBe("includes/urb_engine.lua line 42133: 2 calls, in Example Mod (patch example_mod:urb:1).");
    expect(callerLine(h.callers![1], modName)).toBe("events.lua (module events) line 7: 1 call, in the game's own code.");
    expect(hookSummary({ name: "x", total: 0, missing: true, callers: [] })).toBe("No function of this name existed after the game loaded.");
    expect(hookSummary({ name: "x", total: 0, missing: false, callers: [] })).toBe("Never called during the run.");
    expect(hookSummary({ name: "x", total: 1, missing: false, callers: [{ source: "@a.lua", line: 1, calls: 1 }] })).toBe("Called once from 1 place.");
  });

  it("says where the run stands", () => {
    expect(resultStatus(result)).toBe("The game has closed. This is what it reported.");
    expect(resultStatus({ ...result, running: true })).toBe("The game is running. Close it to see the full result.");
    expect(resultStatus({ ...result, reported: false })).toBe("The game wrote no report for this run, so there is nothing to show.");
  });
});

describe("a diagnostic run in the health card", () => {
  it("is not called a test without something", async () => {
    const { runOutcomeRow } = await import("../../src/lib/diagnostics/health");
    const { sampleRun } = await import("../../src/lib/mock/diagnostics-data");
    const run = { ...sampleRun("clean"), trial: { step: 1, label: "Diagnostic test run", diagnostics: { globals: ["a"], hooks: [] } } };
    const row = runOutcomeRow(run as unknown as Parameters<typeof runOutcomeRow>[0]);
    expect(row.detail.startsWith("Diagnostic test run. ")).toBe(true);
  });
});
