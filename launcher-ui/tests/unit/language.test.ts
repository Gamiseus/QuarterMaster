import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/svelte";
import type { LanguageInfo, SettingsPatch, SettingsView } from "../../src/lib/bindings";
import { appInfo, settingsView } from "./settings-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

let current: SettingsView;
let offline = false;
const german = (installed: boolean): LanguageInfo => ({ code: "de", name: "Deutsch", english_name: "German", version: "1.0.0", authors: [], note: "", installed, download: 1_500_000, update: false });
let shipped: LanguageInfo[] = [];
/** What the service works out from the setting and the packs on the computer. */
function settle() {
  const l = shipped.find((x) => x.code === current.language);
  current.language_used = l?.installed ? l.code : "en";
  current.language_missing = l && !l.installed ? l.code : null;
}

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    settingsUpdate: vi.fn((p: SettingsPatch) => {
      current = { ...current, ...Object.fromEntries(Object.entries(p).filter(([, v]) => v !== null)) };
      settle();
      return ok(current);
    }),
    reveal: vi.fn(() => ok(null)),
    languagesList: vi.fn(() => ok(shipped)),
    languageTexts: vi.fn(() => ok(null)),
    pathsPick: vi.fn(() => ok(["C:\\de.zip"])),
    languageAdd: vi.fn(() => {
      shipped = [german(true)];
      return ok({ language: shipped[0], left_out: ["game.json: \"x\" is too long"] });
    }),
    languageInstall: vi.fn(() => {
      if (offline) return Promise.resolve({ status: "error" as const, error: { kind: "network", message: "The language could not be downloaded.", details: null } });
      shipped = [german(true)];
      return ok(shipped[0]);
    }),
    languageRemove: vi.fn(() => {
      shipped = [];
      return ok(null);
    }),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { languages } from "../../src/lib/stores/languages.svelte";
import { i18n } from "../../src/lib/i18n.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import SettingsScreen from "../../src/screens/settings/SettingsScreen.svelte";
import { renderWithTooltips } from "./harness/render";

beforeEach(() => {
  vi.clearAllMocks();
  current = settingsView();
  offline = false;
  app.startupDone = true;
  app.info = appInfo;
  app.setSettings(current);
});

describe("language picker", () => {
  it("shows each language in its own name, and the saved choice", async () => {
    shipped = [german(true)];
    renderWithTooltips(SettingsScreen);
    const select = screen.getByRole("combobox", { name: /^Language/ });
    expect(select.textContent).toContain("Follow Windows");
    // The select does not open in jsdom; the setting is saved as the picker would save it.
    await app.updateSettings({ language: "de" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: /^Language/ }).textContent).toContain("Deutsch"));
    expect(current.language).toBe("de");
  });

  it("names who translated the language in use", async () => {
    shipped = [{ ...german(true), authors: ["Ann", "Ben"] }];
    renderWithTooltips(SettingsScreen);
    expect(screen.queryByText(/^Translation:/)).toBeNull();
    await app.updateSettings({ language: "de" });
    expect(await screen.findByText("Translation: Ann, Ben")).toBeTruthy();
  });

  it("adds a language from a file, picks it, and goes back to English when it is removed", async () => {
    shipped = [];
    renderWithTooltips(SettingsScreen);
    screen.getByRole("button", { name: "Add from a file" }).click();
    await waitFor(() => expect(current.language).toBe("de"));
    const said = () => toasts.items.map((x) => x.message).join("\n");
    await waitFor(() => expect(said()).toMatch(/Added Deutsch, version 1\.0\.0\.[\s\S]*1 text of the language pack/));
    const remove = await screen.findByRole("button", { name: "Remove this language" });
    remove.click();
    await waitFor(() => expect(current.language).toBe("en"));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Remove this language" })).toBeNull());
  });

  it("downloads a language that is not here before it is used", async () => {
    shipped = [german(false)];
    await languages.load();
    await languages.pick("de");
    expect(commands.languageInstall).toHaveBeenCalledWith("de");
    expect([current.language, current.language_used]).toEqual(["de", "de"]);
    expect(languages.downloading).toBeNull();
    // Here already: only the setting changes.
    await languages.pick("en");
    await languages.pick("de");
    expect(commands.languageInstall).toHaveBeenCalledTimes(1);
  });

  it("keeps the language there was when the download fails", async () => {
    shipped = [german(false)];
    offline = true;
    await languages.load();
    await expect(languages.pick("de")).rejects.toBeTruthy();
    expect([current.language, languages.downloading]).toEqual(["", null]);
  });

  it("has a button for a picked language whose download failed earlier", async () => {
    shipped = [german(false)];
    current = settingsView({ language: "de", language_missing: "de" });
    app.setSettings(current);
    renderWithTooltips(SettingsScreen);
    (await screen.findByRole("button", { name: "Download Deutsch (1.4 MB)" })).click();
    await waitFor(() => expect(app.settings?.language_used).toBe("de"));
    expect(screen.queryByRole("button", { name: /^Download Deutsch/ })).toBeNull();
  });

  it("is offered once when Windows is in it and nobody was asked", async () => {
    shipped = [german(false)];
    app.setSettings(settingsView({ first_run_completed: true, language: "", language_missing: "de" }));
    toasts.items = [];
    await languages.offer();
    await languages.offer();
    const offers = toasts.items.filter((x) => x.message === "QuarterMaster and the game can be in Deutsch.");
    expect(offers).toHaveLength(1);
    offers[0].actions?.find((a) => a.label === "Keep English")?.run();
    await waitFor(() => expect(current.language).toBe("en"));
    expect(commands.languageInstall).not.toHaveBeenCalled();
  });
});

describe("switching the language", () => {
  it("redraws the text on screen without a restart", async () => {
    shipped = [];
    renderWithTooltips(SettingsScreen);
    expect(screen.getByRole("heading", { name: "Appearance" })).toBeTruthy();
    // The pseudo-locale of dev builds stands in for a translation.
    history.replaceState(null, "", "/?lang=xx");
    await i18n.boot();
    await waitFor(() => expect(screen.getByRole("heading", { name: /^\[Åppéáráñçé~+\]$/ })).toBeTruthy());
    expect(document.documentElement.lang).toBe("en");
  });
});
