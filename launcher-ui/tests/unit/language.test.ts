import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/svelte";
import type { SettingsPatch, SettingsView } from "../../src/lib/bindings";
import { appInfo, settingsView } from "./settings-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

let current: SettingsView;
/** The languages the build ships; the picker shows only with more than English. */
let shipped = [{ code: "en", name: "English" }];

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    settingsUpdate: vi.fn((p: SettingsPatch) => {
      current = { ...current, ...Object.fromEntries(Object.entries(p).filter(([, v]) => v !== null)) };
      return ok(current);
    }),
    reveal: vi.fn(() => ok(null)),
  },
}));

vi.mock("../../src/lib/i18n.svelte", async (original) => ({
  ...(await original<typeof import("../../src/lib/i18n.svelte")>()),
  languages: () => shipped,
}));

import { app } from "../../src/lib/stores/app.svelte";
import { i18n } from "../../src/lib/i18n.svelte";
import SettingsScreen from "../../src/screens/settings/SettingsScreen.svelte";
import { renderWithTooltips } from "./harness/render";

beforeEach(() => {
  vi.clearAllMocks();
  current = settingsView();
  app.startupDone = true;
  app.info = appInfo;
  app.setSettings(current);
});

describe("language picker", () => {
  it("is hidden while English is the only language", () => {
    shipped = [{ code: "en", name: "English" }];
    renderWithTooltips(SettingsScreen);
    expect(screen.queryByRole("combobox", { name: /^Language/ })).toBeNull();
  });

  it("shows each language in its own name, and the saved choice", async () => {
    shipped = [
      { code: "en", name: "English" },
      { code: "de", name: "Deutsch" },
    ];
    renderWithTooltips(SettingsScreen);
    const select = screen.getByRole("combobox", { name: /^Language/ });
    expect(select.textContent).toContain("Follow Windows");
    // The select does not open in jsdom; the setting is saved as the picker would save it.
    await app.updateSettings({ language: "de" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: /^Language/ }).textContent).toContain("Deutsch"));
    expect(current.language).toBe("de");
  });
});

describe("switching the language", () => {
  it("redraws the text on screen without a restart", async () => {
    shipped = [{ code: "en", name: "English" }];
    renderWithTooltips(SettingsScreen);
    expect(screen.getByRole("heading", { name: "Appearance" })).toBeTruthy();
    // The pseudo-locale of dev builds stands in for a translation.
    history.replaceState(null, "", "/?lang=xx");
    await i18n.boot();
    await waitFor(() => expect(screen.getByRole("heading", { name: /^\[Åppéáráñçé~+\]$/ })).toBeTruthy());
    expect(document.documentElement.lang).toBe("en");
  });
});
