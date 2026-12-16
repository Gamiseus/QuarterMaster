import { describe, expect, it } from "vitest";
import { crashHint } from "../../src/lib/diagnostics/crash";
import { format, i18n, isLanguageCode, pickLanguage, pseudo, t, tEn } from "../../src/lib/i18n.svelte";

describe("i18n", () => {
  it("fills arguments and leaves unknown ones as written", () => {
    expect(format("Hello {name}, {missing}", "en", { name: "Ann" })).toBe("Hello Ann, {missing}");
  });

  it("picks plural forms by the language's rules", () => {
    const m = { one: "{count} mod", few: "{count} mody", many: "{count} modów", other: "{count} mods" };
    expect(format(m, "en", { count: 1 })).toBe("1 mod");
    expect(format(m, "en", { count: 0 })).toBe("0 mods");
    expect(format(m, "fr", { count: 0 })).toBe("0 mod"); // French counts 0 as one
    expect(format(m, "pl", { count: 3 })).toBe("3 mody");
    expect(format(m, "pl", { count: 5 })).toBe("5 modów");
    expect(format({ other: "{count} x" }, "pl", { count: 3 })).toBe("3 x"); // a missing form falls back to other
  });

  it("matches the wanted languages to the shipped ones", () => {
    const shipped = ["en", "de", "pt-BR", "zh-Hans"];
    expect(pickLanguage(["de-AT", "en"], shipped)).toBe("de");
    expect(pickLanguage(["pt-PT"], shipped)).toBe("pt-BR");
    expect(pickLanguage(["PT-br"], shipped)).toBe("pt-BR");
    expect(pickLanguage(["ja", "zh-Hans-CN"], shipped)).toBe("zh-Hans");
    expect(pickLanguage(["ja"], shipped)).toBe("en");
    expect(pickLanguage([], shipped)).toBe("en");
  });

  it("accepts language codes only", () => {
    for (const ok of ["de", "pt-BR", "zh-Hans", "fil"]) expect(isLanguageCode(ok), ok).toBe(true);
    for (const bad of ["", "DE", "de_DE", "german", "../x", "de-"]) expect(isLanguageCode(bad), bad).toBe(false);
  });

  it("makes the pseudo-locale longer and accented, keeping arguments", () => {
    const p = pseudo({ a: "Save {name}", b: { one: "{count} mod", other: "{count} mods" } });
    expect(p.a).toMatch(/^\[Šávé \{name\}~+\]$/);
    expect((p.b as Record<string, string>).other).toContain("{count}");
  });

  it("follows English for a language the launcher does not ship, and English text stays English", async () => {
    await i18n.apply("de");
    expect(i18n.locale).toBe("en");
    expect(document.documentElement.lang).toBe("en");
    await i18n.apply("");
    expect(i18n.locale).toBe("en"); // jsdom's navigator says en-US
    expect(t("no.such.key")).toBe("[missing: no.such.key]");
    expect(tEn("no.such.key")).toBe("no.such.key");
  });
  it("shows a crash hint by its id, and the report's own text for an id it does not know", () => {
    expect(crashHint("index_nil", "report text")).toMatch(/^Code read a field/);
    expect(crashHint("no_such_hint", "report text")).toBe("report text");
    expect(crashHint(null, "report text")).toBe("report text");
  });
});
