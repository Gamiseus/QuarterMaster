import { describe, expect, it, vi } from "vitest";

/** What the service gives for each language; null without launcher texts. */
const texts: Record<string, Record<string, string>> = {};
vi.mock("../../src/lib/bindings", () => ({
  commands: {
    languageTexts: (code: string) => Promise.resolve({ status: "ok", data: texts[code] ? JSON.stringify(texts[code]) : null }),
  },
}));

import { crashHint } from "../../src/lib/diagnostics/crash";
import { format, i18n, isLanguageCode, pseudo, t, tEn } from "../../src/lib/i18n.svelte";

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

  it("accepts language codes only", () => {
    for (const ok of ["de", "pt-BR", "zh-Hans", "fil"]) expect(isLanguageCode(ok), ok).toBe(true);
    for (const bad of ["", "DE", "de_DE", "german", "../x", "de-"]) expect(isLanguageCode(bad), bad).toBe(false);
  });

  it("makes the pseudo-locale longer and accented, keeping arguments", () => {
    const p = pseudo({ a: "Save {name}", b: { one: "{count} mod", other: "{count} mods" } });
    expect(p.a).toMatch(/^\[Šávé \{name\}~+\]$/);
    expect((p.b as Record<string, string>).other).toContain("{count}");
  });

  it("shows a pack's texts, English where it has none, and English for a pack without launcher texts", async () => {
    texts.de = { "common.cancel": "Abbrechen", "common.close": "" };
    await i18n.apply("de");
    expect(i18n.locale).toBe("de");
    expect(document.documentElement.lang).toBe("de");
    expect(t("common.cancel")).toBe("Abbrechen");
    expect(t("common.close")).toBe(tEn("common.close"));
    expect(tEn("common.cancel")).toBe("Cancel");
    // A pack for the game only, a broken answer, and English itself.
    for (const code of ["fr", "nonsense!", "en"]) {
      await i18n.apply(code);
      expect(i18n.locale, code).toBe("en");
      expect(t("common.cancel"), code).toBe("Cancel");
    }
    expect(t("no.such.key")).toBe("[missing: no.such.key]");
    expect(tEn("no.such.key")).toBe("no.such.key");
  });

  it("asks again for a pack that was replaced", async () => {
    texts.de = { "common.cancel": "Alt" };
    i18n.forget();
    await i18n.apply("de");
    texts.de = { "common.cancel": "Neu" };
    await i18n.apply("de");
    expect(t("common.cancel")).toBe("Alt");
    i18n.forget();
    await i18n.apply("de");
    expect(t("common.cancel")).toBe("Neu");
    await i18n.apply("en");
  });

  it("shows a crash hint by its id, and the report's own text for an id it does not know", () => {
    expect(crashHint("index_nil", "report text")).toMatch(/^Code read a field/);
    expect(crashHint("no_such_hint", "report text")).toBe("report text");
    expect(crashHint(null, "report text")).toBe("report text");
  });
});
