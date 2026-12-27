import { describe, expect, it, vi } from "vitest";

/** What the service gives for each language; null without launcher texts. */
const texts: Record<string, Record<string, string>> = {};
vi.mock("../../src/lib/bindings", () => ({
  commands: {
    languageTexts: (code: string) => Promise.resolve({ status: "ok", data: texts[code] ? JSON.stringify(texts[code]) : null }),
  },
}));

import { format, i18n, t, tEn } from "../../src/lib/i18n.svelte";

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

});
