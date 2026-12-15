import { describe, expect, it } from "vitest";
import type { DetectedConflict, FileStat, PatchDetail, PatchExecutionRecord } from "../../src/lib/bindings";
import { diagnosticConflicts, semanticConflicts } from "../../src/lib/mock/fixtures";
import { explainConflict, isModuleCompileError, isNote, isRecordless, isSemantic, isShadowed, keyLabel, semanticName, unlistedConflicts } from "../../src/lib/patches/explain";
import { retargetAnchors } from "../../src/lib/patches/fixes";

const names: Record<string, string> = { "ai-tweaks": "AI Tweaks", "tactical-hud": "Tactical HUD", gcore: "GCore" };
const modName = (id: string) => names[id] ?? id;

function detail(id: string, mod: string, pattern: string, position: "at" | "after" | "before", payload = "x"): PatchDetail {
  return {
    patch_id: id, name: id[0].toUpperCase() + id.slice(1), mod_id: mod, source_file: "", priority: 50,
    definition: { pattern: { pattern, position, target: "hud.lua", payload, id, name: id, priority: null } },
    positions: [], declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [],
    disabled: false, replaces_patch_id: null,
  };
}

function rec(id: string, mod: string, start: number, end: number, status: PatchExecutionRecord["status"] = "applied"): PatchExecutionRecord {
  return {
    patch_id: id, patch_name: id, mod_id: mod, source_file: "", target_file: "hud.lua", patch_type: "pattern",
    priority: 50, matched_count: 1, expected_count: 1, on_failure: "warn", status, warnings: [],
    regions: status === "applied" ? [{ start_line: start, end_line: end }] : [],
  };
}

function conflict(kind: string, over: Partial<DetectedConflict> = {}): DetectedConflict {
  return {
    id: `${kind}:1`, severity: "error", kind, target_file: "hud.lua", mod_a_id: "tactical-hud", mod_b_id: "ai-tweaks",
    patch_a_id: "radar", patch_b_id: "overlay", description: "Raw description.", suggestions: [], ...over,
  };
}

describe("explainConflict", () => {
  it("explain_each_kind", () => {
    // B replaces line 41; A adds code after it.
    const a = detail("radar", "tactical-hud", "  drawRadar()", "after");
    const b = detail("overlay", "ai-tweaks", "  drawRadar()", "at");
    const records = [rec("overlay", "ai-tweaks", 41, 41), rec("radar", "tactical-hud", 0, 0, "zero_matches")];
    expect(explainConflict(conflict("broken_anchor_replaced"), { a, b, records, modName })).toBe(
      'AI Tweaks replaces line 41 of hud.lua. Tactical HUD adds code after that line, so "Radar" can no longer find it.',
    );

    const aAt = detail("radar", "tactical-hud", "  drawRadar()", "at");
    expect(explainConflict(conflict("broken_anchor_replaced"), { a: aAt, b, records, modName })).toContain(
      "Tactical HUD replaces that line too",
    );

    expect(explainConflict(conflict("broken_anchor_order", { mod_b_id: null, patch_b_id: null }), { a, records: [], modName })).toBe(
      'Tactical HUD\'s "Radar" cannot find the line it looks for in hud.lua: drawRadar()',
    );

    const overlap = [rec("radar", "tactical-hud", 10, 14), rec("overlay", "ai-tweaks", 12, 18)];
    expect(explainConflict(conflict("overlapping_region"), { records: overlap, modName })).toBe(
      "Tactical HUD and AI Tweaks both change lines 12 to 14 of hud.lua. AI Tweaks runs later, so its change is what the game gets there.",
    );

    expect(explainConflict(conflict("duplicate_module", { target_file: "util" }), { records: [], modName })).toBe(
      'Tactical HUD and AI Tweaks both add the module "util". The one loaded last, AI Tweaks, replaces the other.',
    );

    expect(explainConflict(conflict("something_new"), { records: [], modName })).toBe("Raw description.");
  });
});

describe("explainConflict for the simulation checks", () => {
  const say = (c: DetectedConflict) => explainConflict(c, { records: [], modName });
  const named = (kind: string) => {
    const c = diagnosticConflicts.find((x) => x.kind === kind);
    if (!c) throw new Error(kind);
    return c;
  };

  it("gives every new kind its own text", () => {
    const kinds = diagnosticConflicts.map((c) => c.kind);
    expect(kinds).toEqual(["shadowed_file", "target_matches_several", "target_without_boundary", "patch_aborts_file", "sites_gained", "multi_match", "var_collision"]);
    for (const c of diagnosticConflicts) expect(say(c)).not.toBe(c.description);
  });

  it("says what each finding means for the game", () => {
    expect(say(named("shadowed_file"))).toBe("GCore replaces includes/ser.lua with a module of its own, so the game never runs includes/ser.lua or the patches on it.");
    expect(say(named("target_matches_several"))).toBe(`AI Tweaks's "ai-ser" names its file "ser.lua", which matches more than one game file. The game patches each of them.`);
    expect(say(named("target_without_boundary"))).toBe(`AI Tweaks's "ai-ser" also patches includes/binser.lua, because the game matches the end of the file path.`);
    expect(say(named("patch_aborts_file"))).toBe(`gmenu's "menu-entry" cannot find its line in main.lua and is set to stop when that happens, so the game fails to load main.lua and stops with a Lua error.`);
    expect(say(named("sites_gained"))).toBe(`GCore's code has a copy of the line AI Tweaks's "ai-overlay" looks for in scripts/ai.lua, so "ai-overlay" also adds its code there.`);
    expect(say(named("multi_match"))).toBe(`GCore's "core-targets" has no match count and matches more than one place in scripts/ai.lua, so it runs at each of them.`);
    expect(say(named("var_collision"))).toBe("AI Tweaks and GCore set the same variable to different values. The game uses GCore's value in every patch.");
  });

  it("tells notes and shadowed records apart", () => {
    expect(diagnosticConflicts.filter(isNote).map((c) => c.kind)).toEqual(["multi_match"]);
    const r = rec("ser-fix", "ai-tweaks", 1, 1);
    expect(isShadowed(r)).toBe(false);
    expect(isShadowed({ ...r, warnings: ["shadowed_by_module:gcore: 'includes/ser' from 'gcore' replaces this file, so this patch does not run in the game"] })).toBe(true);
  });

  it("lists apart the conflicts no file shows", () => {
    const stat = (f: string): FileStat => ({ target_file: f, original_lines: 1, patched_lines: 1, patches: 1, mods: [], broken: 0, conflicts: 0 });
    const stats = ["includes/ser.lua", "includes/binser.lua", "scripts/ai.lua"].map(stat);
    // A module or a variable has no record; main.lua is not a changed file here. Notes never.
    expect(unlistedConflicts(diagnosticConflicts, stats).map((c) => c.kind)).toEqual(["shadowed_file", "target_matches_several", "patch_aborts_file", "var_collision"]);
    expect(unlistedConflicts(diagnosticConflicts, [...stats, stat("main.lua"), stat("ser.lua")]).map((c) => c.kind)).toEqual(["shadowed_file", "var_collision"]);
  });
});

describe("semantic checks", () => {
  const all: Record<string, string> = { ...names, gconsole: "GConsole", gdumper: "GDumper", gmenu: "GMenu" };
  const say = (c: DetectedConflict) => explainConflict(c, { records: [], modName: (id) => all[id] ?? id });
  const find = (kind: string, severity = "warning") => {
    const c = semanticConflicts.find((x) => x.kind === kind && x.severity === severity);
    if (!c) throw new Error(kind);
    return c;
  };

  it("gives every finding its own why text", () => {
    expect(semanticConflicts.map((c) => c.kind)).toEqual([
      "capture_before_define", "redefined_global", "dead_code", "dead_code", "early_return_shadow",
      "table_literal_reset", "shared_file_writer", "shared_file_writer", "key_collision", "double_hook",
      "bypassed_hook", "shared_field", "name_collision", "block_balance", "moved_scope", "free_name_changed",
    ]);
    for (const c of semanticConflicts) {
      expect(isSemantic(c)).toBe(true);
      expect(say(c)).not.toBe(c.description);
    }
    expect(diagnosticConflicts.some(isSemantic)).toBe(false);
  });

  it("names the global or function the finding is about", () => {
    expect(semanticConflicts.map(semanticName)).toEqual([
      "loadModSettings", "saveModSettings", "love.keypressed", "love.keypressed", "love.keypressed",
      "modSettings", "mod_settings.lua", "mod_settings.lua", "ctrl+f9", "loadModSettings",
      "calcDamage", "pathQueue", "menuPage=85", "main.lua", "love.draw", "dt",
    ]);
    expect(semanticName(diagnosticConflicts[0])).toBe("");
  });

  it("says what each finding means for the game", () => {
    expect(say(find("capture_before_define"))).toBe(`AI Tweaks's "ai-tweaks:copy" keeps a copy of loadModSettings from before GCore defines it, so it calls the old loadModSettings (or nothing), not GCore's.`);
    expect(say(find("redefined_global"))).toBe("AI Tweaks and GCore both define saveModSettings. GCore's runs later and replaces AI Tweaks's, so AI Tweaks's saveModSettings never runs.");
    expect(say(find("dead_code"))).toBe(`GCore's "gcore:f5" adds code to main.lua inside an "if" that is never true (from GConsole), so that code never runs.`);
    expect(say(find("dead_code", "info"))).toBe(`GConsole's "gconsole:f5" turns off some of the game's code in main.lua with an "if" that is never true.`);
    expect(say(find("early_return_shadow"))).toBe(`GDumper's "gdumper:keys" returns from love.keypressed before GCore's "gcore:keys" code in main.lua, so that code never runs.`);
    const unknown = { ...find("redefined_global"), description: "Which one runs last depends on when the game calls the code around them; the last one replaces the other." };
    expect(say(unknown)).toBe("AI Tweaks and GCore both define saveModSettings. The one that runs last replaces the other, and which one that is depends on when the game calls their code.");
  });

  it("says what the writer, key, table and hook findings mean", () => {
    expect(say(find("table_literal_reset"))).toBe("GCore sets modSettings to a new table after AI Tweaks adds to it, so what AI Tweaks added is gone.");
    expect(say(find("shared_file_writer"))).toBe("AI Tweaks and GCore both save mod_settings.lua. GCore writes the whole file without reading it first, so it can drop what AI Tweaks saved.");
    expect(say(find("shared_file_writer", "info"))).toBe("GCore and AI Tweaks both save mod_settings.lua. Both read it first and keep what is in it.");
    const neither = { ...find("shared_file_writer"), description: "Neither reads the file first, so the one that writes last drops what the other saved." };
    expect(say(neither)).toBe("AI Tweaks and GCore both save mod_settings.lua without reading it first, so the one that saves last drops what the other saved.");
    expect(say(find("key_collision"))).toBe("GCore and GConsole both use Ctrl+F9, so both act when it is pressed.");
    const released = { ...find("key_collision"), description: "Both run when the player releases Ctrl+F9." };
    expect(say(released)).toBe("GCore and GConsole both use Ctrl+F9, so both act when it is released.");
    expect(say(find("double_hook"))).toBe("AI Tweaks and GCore both wrap loadModSettings, but GCore's wrapper does not call AI Tweaks's, so AI Tweaks's wrapper never runs.");
  });

  it("says what the hook, field, name, block and moved-code findings mean", () => {
    expect(say(find("bypassed_hook"))).toBe(`GCore replaces every call of calcDamage in the game's code, but AI Tweaks's "ai-tweaks:threat" still calls it, so GCore's change does not reach that code.`);
    const test = { ...find("bypassed_hook"), id: "semantic:bypassed_hook:main.lua:ai-tweaks:threat:gcore:hostility@u.faction ~= t.faction", description: "Patch 'threat' (from 'ai-tweaks') tests `u.faction ~= t.faction` itself at main.lua line 12." };
    expect(say(test)).toBe(`GCore replaces every "u.faction ~= t.faction" test in the game's code, but AI Tweaks's "ai-tweaks:threat" still tests it, so GCore's change does not reach that code.`);
    expect(say(find("shared_field", "info"))).toBe("GCore and AI Tweaks both keep their own data in the pathQueue field of game objects. The game never uses that field, so check that both mean the same by it.");
    expect(say(find("name_collision"))).toBe("GMenu and AI Tweaks both use menu page 85, which the game does not use, so their screens share one page number.");
    const button = { ...find("name_collision"), id: "semantic:name_collision:main.lua:gmenu:page:ai-tweaks:page@menu_modsButton" };
    expect(say(button)).toBe("GMenu and AI Tweaks both add a button whose click calls menu_modsButton, so both buttons do the same thing.");
    expect(say(find("block_balance"))).toBe(`AI Tweaks's "ai-tweaks:open" and "ai-tweaks:close" open and close one block in main.lua, but "ai-tweaks:close" is turned off, so the blocks no longer match and main.lua does not compile.`);
    const fewer = { ...find("block_balance"), description: "Patch 'open' (from 'ai-tweaks') opens a block in main.lua that patch 'close' of the same mod closes, but 'close' applied at fewer places. The file is left with 1 block never closed, so it does not compile." };
    expect(say(fewer)).toBe(`AI Tweaks's "ai-tweaks:open" and "ai-tweaks:close" open and close one block in main.lua, but "ai-tweaks:close" applies at fewer places, so the blocks no longer match and main.lua does not compile.`);
    const failed = { ...find("block_balance"), description: "... but 'close' did not apply. ..." };
    expect(say(failed)).toContain(`but "ai-tweaks:close" did not apply, so`);
    const lone = { ...find("block_balance"), mod_b_id: null, patch_b_id: null };
    expect(say(lone)).toBe(`AI Tweaks's "ai-tweaks:open" opens and closes a different number of blocks in main.lua, so main.lua may not compile.`);
    expect(say(find("moved_scope"))).toBe(`With this fix, AI Tweaks's "ai-tweaks:move" runs in love.draw instead of where its author put it, so it runs at another time and sees other variables.`);
    expect(say(find("free_name_changed"))).toBe(`With this fix, dt in AI Tweaks's "ai-tweaks:move" means another variable than the one its author wrote it for.`);
  });

  it("shows key names as the player sees them", () => {
    expect(keyLabel("ctrl+f9")).toBe("Ctrl+F9");
    expect(keyLabel("alt+ctrl+shift+d")).toBe("Alt+Ctrl+Shift+D");
    expect(keyLabel("escape")).toBe("escape");
    expect(keyLabel("ctrl++")).toBe("Ctrl++");
  });

  it("shows the guard over the game's code as a note, the rest as warnings", () => {
    expect(semanticConflicts.filter(isNote).map((c) => c.id)).toEqual([
      "semantic:dead_code:main.lua:gconsole:f5:-@love.keypressed",
      "semantic:shared_file_writer:main.lua:gcore:settings:ai-tweaks:save@mod_settings.lua",
      "semantic:shared_field:includes/pathfinding:gcore:pathfinding:ai-tweaks:halt@pathQueue",
    ]);
    expect(semanticConflicts.some((c) => c.severity === "error")).toBe(false);
    expect(semanticConflicts.some(isRecordless)).toBe(false);
  });
});

describe("module checks", () => {
  const say = (c: DetectedConflict) => explainConflict(c, { records: [], modName });
  const moduleError = conflict("compile_error", {
    id: "compile-module:includes/ser:gcore:ser", target_file: "includes/ser", mod_a_id: "gcore", mod_b_id: null,
    patch_a_id: "gcore:ser", patch_b_id: null, description: "Module 'includes/ser' from 'gcore' (ser.lua) does not compile: line 3: 'end' expected.",
  });
  const fileError = conflict("compile_error", { id: "compile:includes/ser.lua:gcore:x", target_file: "includes/ser.lua" });

  it("says a patch on a module never runs", () => {
    const c = conflict("target_is_module", { severity: "warning", target_file: "lib/util.lua", mod_a_id: "tactical-hud", mod_b_id: "gcore", patch_a_id: "radar" });
    expect(say(c)).toBe(`Tactical HUD's "radar" targets lib/util.lua, which is GCore's module, not a game file. Modules are not patch targets, so the patch never runs.`);
  });

  it("tells a module that does not compile from a patched file, and lists it apart", () => {
    expect(isModuleCompileError(moduleError)).toBe(true);
    expect(isModuleCompileError(fileError)).toBe(false);
    expect(say(moduleError)).toBe(moduleError.description);
    const replaced = conflict("replaced_module_compile_error", { severity: "warning", target_file: "util" });
    expect([moduleError, fileError, replaced].map(isRecordless)).toEqual([true, false, true]);
    const stat: FileStat = { target_file: "includes/ser", original_lines: 1, patched_lines: 1, patches: 1, mods: [], broken: 0, conflicts: 0 };
    expect(unlistedConflicts([moduleError], [stat]).map((c) => c.id)).toEqual([moduleError.id]);
  });
});

describe("explainConflict with the patch that took the line", () => {
  it("says what the other patch did to the line", () => {
    const a = detail("radar", "tactical-hud", "  drawRadar()", "after");
    const consumer = (kind: NonNullable<DetectedConflict["consumer"]>["kind"], new_text: string | null) =>
      conflict("broken_anchor_replaced", { consumer: { patch_id: "overlay", mod_id: "ai-tweaks", kind, site_line: 5, old_text: "  drawRadar()", new_text } });
    const say = (c: DetectedConflict) => explainConflict(c, { a, records: [], modName });
    expect(say(consumer("replaced_by_block", ["  if spotted then", "    drawThreats()"].join("\n")))).toBe(
      'AI Tweaks replaces line 5 of hud.lua with 2 lines of its own. Tactical HUD adds code after that line, so "Radar" can no longer find it.',
    );
    expect(say(consumer("rewritten_1to1", "  drawThreats()"))).toBe(
      'AI Tweaks replaces line 5 of hud.lua. Tactical HUD adds code after that line, so "Radar" can no longer find it.',
    );
    expect(say(consumer("deleted", null))).toBe('AI Tweaks removes line 5 of hud.lua. Tactical HUD adds code after that line, so "Radar" can no longer find it.');
    expect(say(consumer("reemitted", "  drawRadar()"))).toContain('writes "drawRadar()" back, but not the lines around it');
    expect(say(consumer("split", "  drawGrid()"))).toContain("adds code between the lines");
  });

  it("explains lost places", () => {
    const a = detail("radar", "tactical-hud", "  drawRadar()", "after");
    const c = conflict("sites_lost", { sites_lost: [1, 3] });
    expect(explainConflict(c, { a, records: [], modName })).toBe(`Tactical HUD's "Radar" lost 1 of its 3 places in hud.lua to AI Tweaks. It still adds its code at the others.`);
  });
});

describe("retargetAnchors", () => {
  it("retarget_offers_only_the_nearest_clean_line", () => {
    const c = conflict("broken_anchor_replaced", { patch_b_id: "overlay" });
    const records = [rec("overlay", "ai-tweaks", 5, 5)];
    const candidates = [
      { line: 3, text: "function hud.draw()", matches_in_file: 1 },
      { line: 4, text: "  drawHealth()", matches_in_file: 2 },
      { line: 5, text: "  drawThreats()", matches_in_file: 1 },
      { line: 6, text: "  drawUnits()", matches_in_file: 1 },
    ];
    // The other mod's new line is not offered here any more: the region options cover it.
    expect(retargetAnchors(c, records, candidates)).toEqual([{ pattern: "drawUnits()", label: "Anchor on the nearest unchanged line", nearest: true }]);
    // Line 4 matches twice and is never offered; the text before vars is the pattern.
    const raw = candidates.map((x) => (x.line === 6 ? { ...x, text: "  drawUnits(5)", raw_text: "  drawUnits([count])" } : x));
    expect(retargetAnchors(c, records, raw).map((r) => r.pattern)).toEqual(["drawUnits([count])"]);
  });
});

describe("fixOptions", () => {
  it("offers no anchor on the other mod's new line, and moves a live patch with a fix", async () => {
    const { fixOptions } = await import("../../src/lib/patches/fixes");
    const c = conflict("broken_anchor_replaced");
    const retargets = [{ pattern: "drawUnits()", label: "Anchor on the nearest unchanged line", nearest: true }];
    const ctx = (position: "at" | "after") => ({
      a: detail("radar", "tactical-hud", "  drawRadar()", position), aDependents: [], bDependents: [], retargets, name: (id: string) => id,
    });
    const labels = (position: "at" | "after") => fixOptions(c, ctx(position)).map((o) => o.label);
    expect(labels("at").filter((l) => l.startsWith("Anchor"))).toEqual([]);
    expect(labels("after").filter((l) => l.startsWith("Anchor"))).toEqual(["Anchor on the nearest unchanged line: drawUnits()"]);
    expect(labels("after")).toEqual(["Run overlay before radar", "Run radar before overlay", "Anchor on the nearest unchanged line: drawUnits()", "Disable radar", "Disable overlay"]);
    const move = fixOptions(c, { ...ctx("after"), moveSites: [{ context: "drawRadar()", ordinal: 2 }] }).find((o) => o.key === "retarget:drawUnits()");
    expect(move?.action).toEqual({
      type: "anchor",
      change: { kind: "anchor", patch_id: "radar", anchors: [{ pattern: "drawUnits()", exact: true, position: "after" }], sites: [{ context: "drawRadar()", ordinal: 2 }] },
    });
    expect(move?.changes).toBeNull();
    // A copy for a patch that moves by copy.
    const copy = fixOptions(c, { ...ctx("after"), moveByCopy: true }).find((o) => o.key === "retarget:drawUnits()");
    expect(copy?.action.type).toBe("glue");
  });
});
