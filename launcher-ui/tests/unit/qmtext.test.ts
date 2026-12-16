import { describe, expect, it } from "vitest";
import en from "../../src/locales/en.json";
import { i18n, matchTemplate, qm } from "../../src/lib/i18n.svelte";

const key = (text: string) => Object.entries(en as Record<string, unknown>).find(([k, v]) => k.startsWith("qm.") && v === text)?.[0];

describe("QuarterMaster's messages", () => {
  it("are matched to their template, values in order", () => {
    const found = matchTemplate("The fullscreen type must be desktop or exclusive (got windowed).");
    expect(found).toEqual({ key: key("The fullscreen type must be desktop or exclusive (got {1})."), values: ["windowed"] });
    expect(matchTemplate("Nothing QuarterMaster ever writes")).toBeNull();
  });

  it("prefer the template with the most fixed text", () => {
    const text = "example_mod: qm.toml: tank sprites.body: there is no file art/a.png in the mod; the game's image stays";
    const found = matchTemplate(text);
    expect(found?.key).toBe(key("{1}: qm.toml: {2} sprites.{3}: there is no file {4} in the mod; the game's image stays"));
    expect(found?.values).toEqual(["example_mod", "tank", "body", "art/a.png"]);
  });

  it("stay as they are in English", () => {
    expect(qm("The fullscreen type must be desktop or exclusive (got windowed).")).toBe(
      "The fullscreen type must be desktop or exclusive (got windowed).",
    );
    expect(qm(null)).toBeNull();
    expect(qm(undefined)).toBeUndefined();
  });

  it("are shown in the language picked: values kept, nested messages, lines and a leading name", async () => {
    history.replaceState(null, "", "?lang=xx");
    await i18n.boot();
    expect(i18n.locale).toBe("xx");
    const one = qm("The fullscreen type must be desktop or exclusive (got windowed).");
    expect(one).toMatch(/^\[Thé .*\(göt windowed\)\.~+\]$/u);
    // A value that is itself a message is translated too.
    const inner = "army.stats.rgCapable must be 0 or 1.";
    expect(qm(inner)).toMatch(/^\[army\..*~+\]$/);
    const full = "The fullscreen type must be desktop or exclusive (got windowed).";
    expect(qm(`example_mod: settings.toml: ${full}`)).toBe(`example_mod: settings.toml: ${qm(full)}`);
    expect(qm(`${inner}\nNothing QuarterMaster ever writes`)).toBe(`${qm(inner)}\nNothing QuarterMaster ever writes`);
    expect(qm("Nothing QuarterMaster ever writes")).toBe("Nothing QuarterMaster ever writes");
  });
});
