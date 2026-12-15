import { describe, expect, it } from "vitest";
import { canDisableSuspect, frameOwner, unownedNote, valueText } from "../../src/lib/diagnostics/crash";
import { crash } from "./diag-fixtures";

const finding = (mod_id: string | null, confidence: string) => ({
  kind: "mod_value",
  confidence,
  mod_id,
  patch_id: null,
  patch_name: null,
  text: "t",
});

describe("crash report helpers", () => {
  it("valueText shows each kind of value", () => {
    const v = (value_type: string, value: string) => ({ expr: "e", scope: "expr", value_type, value, from: [] });
    expect(valueText(v("string", "abc"))).toBe('"abc"');
    expect(valueText(v("nil", ""))).toBe("nil");
    expect(valueText(v("number", "3"))).toBe("3");
    expect(valueText(v("table", "name=x"))).toBe("table (name=x)");
    expect(valueText(v("function", ""))).toBe("function");
  });

  it("frameOwner names the owner", () => {
    const f = (owner: string, mod_id: string | null = null) => ({
      file: "f", line: 1, function: null, owner, mod_id, patch_id: null, label: "f:1", crash: false,
    });
    const name = (id: string) => id.toUpperCase();
    expect(frameOwner(f("quartermaster"), name)).toBe("QuarterMaster");
    expect(frameOwner(f("c"), name)).toBe("built-in");
    expect(frameOwner(f("game"), name)).toBe("game");
    expect(frameOwner(f("mod", "m"), name)).toBe("M");
    expect(frameOwner(f("patch"), name)).toBe("a mod not loaded now");
  });

  it("canDisableSuspect needs a finding that is sure enough", () => {
    expect(canDisableSuspect(crash("a"))).toBe(false);
    expect(canDisableSuspect(crash("a", { suspected_mod_id: "m" }))).toBe(true);
    expect(canDisableSuspect(crash("a", { suspected_mod_id: "m", findings: [finding("m", "low")] }))).toBe(false);
    expect(canDisableSuspect(crash("a", { suspected_mod_id: "m", findings: [finding("m", "medium")] }))).toBe(true);
    expect(canDisableSuspect(crash("a", { suspected_mod_id: "m", findings: [finding("o", "high")] }))).toBe(false);
  });

  it("unownedNote only for a report that read the crash and found nothing", () => {
    expect(unownedNote(crash("a"))).toBeNull();
    expect(unownedNote(crash("a", { evidence: "none" }))).toBeNull();
    expect(unownedNote(crash("a", { evidence: "full", findings: [finding(null, "medium")] }))).toBeNull();
    expect(unownedNote(crash("a", { evidence: "partial", crashing_file: null }))).toBe("Nothing ties this crash to a mod.");
    expect(unownedNote(crash("a", { evidence: "full" }))).toContain("It failed in scripts/ui/hud.lua:41,");
  });
});
