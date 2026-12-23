import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { SettingsPatch, SettingsView } from "../../src/lib/bindings";
import { appInfo, settingsView } from "./settings-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

let current: SettingsView;

/** Applies a patch like the backend does: null means unchanged. */
function applyPatch(p: SettingsPatch): SettingsView {
  const next = { ...current };
  for (const [k, v] of Object.entries(p)) {
    if (v === null || k === "clear_workspace_mods_dir") continue;
    (next as Record<string, unknown>)[k] = v;
  }
  if (p.clear_workspace_mods_dir) next.workspace_mods_dir = null;
  current = next;
  return next;
}

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    settingsUpdate: vi.fn((p: SettingsPatch) => ok(applyPatch(p))),
    languagesList: vi.fn(() => ok([])),
    onboardingComplete: vi.fn((p: SettingsPatch) => ok({ ...applyPatch(p), first_run_completed: true })),
    pathsAutoDetect: vi.fn(() =>
      ok({
        game_exe_path: "D:\\Steam\\steamapps\\common\\Mud and Blood\\mnb.exe",
        save_dir_path: "C:\\Users\\me\\AppData\\Roaming\\mnb",
        workspace_mods_dir: null,
        library_dir_path: "C:\\QuarterMaster\\library",
        is_steam: true,
        game_version: "3.0.0",
      }),
    ),
    reveal: vi.fn(() => ok(null)),
    workspaceSync: vi.fn(() => ok(77)),
    updatesRefresh: vi.fn(() => ok(78)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { setup } from "../../src/lib/stores/setup.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import OnboardingDialog from "../../src/screens/onboarding/OnboardingDialog.svelte";
import SettingsScreen from "../../src/screens/settings/SettingsScreen.svelte";
import { renderWithTooltips } from "./harness/render";

const patches = () => vi.mocked(commands.settingsUpdate).mock.calls.map((c) => c[0]);

beforeEach(() => {
  vi.clearAllMocks();
  current = settingsView();
  toasts.items = [];
  game.status = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
  game.banner = null;
  app.startupDone = true;
  app.info = appInfo;
  app.setSettings(current);
});

describe("settings screen", () => {
  it("debug_and_developer_switches_save_their_settings", async () => {
    renderWithTooltips(SettingsScreen);
    expect(screen.queryByRole("switch", { name: "Show the game console" })).toBeNull();
    const debug = screen.getByRole("switch", { name: "Debug mode" });
    expect((debug as HTMLInputElement).checked).toBe(false);
    await userEvent.click(debug);
    await waitFor(() => expect(patches().at(-1)?.debug_mode).toBe(true));
    const dev = screen.getByRole("switch", { name: "Developer commands" });
    expect((dev as HTMLInputElement).checked).toBe(false);
    await userEvent.click(dev);
    await waitFor(() => expect(patches().at(-1)?.dev_commands).toBe(true));
  });

  it("update_switches_save_and_check_now_runs_a_check", async () => {
    renderWithTooltips(SettingsScreen);
    const check = screen.getByRole("switch", { name: "Check for updates automatically" });
    expect((check as HTMLInputElement).checked).toBe(true);
    await userEvent.click(check);
    await waitFor(() => expect(patches().at(-1)?.auto_check_updates).toBe(false));
    await userEvent.click(screen.getByRole("switch", { name: "Install mod updates automatically" }));
    await waitFor(() => expect(patches().at(-1)?.auto_install_updates).toBe(true));
    await userEvent.click(screen.getByRole("button", { name: "Check now" }));
    await waitFor(() => expect(commands.updatesRefresh).toHaveBeenCalledTimes(1));
    expect(screen.queryByText(/token/i)).toBeNull();
  });

  it("colour_vision_and_contrast_save_and_apply", async () => {
    renderWithTooltips(SettingsScreen);
    // One row like the other settings: the modes are in a select, the help names the one in use.
    const row = screen.getByRole("group", { name: "Colour vision" });
    expect(within(row).getByText("The default colours.")).toBeTruthy();
    expect(within(row).getByRole("combobox", { name: /^Colour vision/ })).toBeTruthy();
    // The select does not open in jsdom; picking an option is covered in tests/e2e/settings.spec.ts.
    await app.updateSettings({ color_vision: "deutan" });
    await waitFor(() => expect(document.documentElement.dataset.cvd).toBe("deutan"));
    await waitFor(() => expect(within(row).getByText(/^Red-green, green weak\./)).toBeTruthy());
    // The four status badges are shown once, in the colours of the mode in use.
    const previews = document.querySelectorAll("[data-cvd-preview]");
    expect([...previews].map((p) => p.getAttribute("data-cvd-preview"))).toEqual(["deutan"]);
    expect(previews[0].querySelectorAll(".qm-status-icon")).toHaveLength(4);

    await userEvent.click(screen.getByRole("switch", { name: "High contrast" }));
    await waitFor(() => expect(document.documentElement.dataset.contrast).toBe("high"));
    await app.updateSettings({ color_vision: "standard", high_contrast: false });
    expect(document.documentElement.dataset.cvd).toBeUndefined();
  });

  it("text_size_saves_when_the_slider_settles", async () => {
    renderWithTooltips(SettingsScreen);
    const slider = screen.getByRole("slider", { name: "Text size" }) as HTMLInputElement;
    await fireEvent.input(slider, { target: { value: "1.5" } });
    expect(screen.getByText("150%")).toBeTruthy();
    expect(patches().some((p) => p.text_scale !== null)).toBe(false);
    await fireEvent.change(slider);
    await waitFor(() => expect(patches().at(-1)?.text_scale).toBe(1.5));
    await waitFor(() => expect(document.documentElement.style.getPropertyValue("--qm-text-14")).toBe("21px"));
    await app.updateSettings({ text_scale: 1 });
    expect(document.documentElement.style.getPropertyValue("--qm-text-14")).toBe("");
  });

  it("backups_saved_on_blur_not_per_keystroke", async () => {
    renderWithTooltips(SettingsScreen);
    const field = screen.getByRole("spinbutton", { name: "Keep auto-backups" }) as HTMLInputElement;
    await userEvent.clear(field);
    await userEvent.type(field, "250");
    expect(commands.settingsUpdate).not.toHaveBeenCalled();
    await fireEvent.blur(field);
    await waitFor(() => expect(patches()).toEqual([expect.objectContaining({ max_save_backups: 100 })]));
    await waitFor(() => expect(field.value).toBe("100"));
  });

  it("auto_detect_fills_path_field", async () => {
    renderWithTooltips(SettingsScreen);
    const row = screen.getByRole("group", { name: "Game executable (mnb.exe)" });
    await userEvent.click(within(row).getByRole("button", { name: "Auto-detect" }));
    await waitFor(() =>
      expect(patches().at(-1)?.game_exe_path).toBe("D:\\Steam\\steamapps\\common\\Mud and Blood\\mnb.exe"),
    );
    await waitFor(() => expect(within(row).getByText("D:\\Steam\\steamapps\\common\\Mud and Blood\\mnb.exe")).toBeTruthy());
  });

  it("folders_open_calls_reveal_kind", async () => {
    renderWithTooltips(SettingsScreen);
    const folders = screen.getByRole("list", { name: "Folders" });
    await userEvent.click(within(folders).getByRole("button", { name: "Open the logs folder" }));
    await userEvent.click(within(folders).getByRole("button", { name: "Open the game folder" }));
    expect(vi.mocked(commands.reveal).mock.calls.map((c) => c[0])).toEqual(["logs", "game_dir"]);
  });

  it("shows the about facts", () => {
    renderWithTooltips(SettingsScreen);
    const about = screen.getByRole("list", { name: "About QuarterMaster" });
    expect(within(about).getByText("1.0.0-test")).toBeTruthy();
    expect(within(about).getByText("Beside the program")).toBeTruthy();
    expect(within(about).getByText("3.0.0")).toBeTruthy();
  });
});

describe("onboarding", () => {
  // The AppData check has answered: nothing was found.
  beforeEach(() => {
    setup.legacy = null;
    setup.legacyChecked = true;
  });

  it("onboarding_set_up_later_completes_with_empty_patch", async () => {
    app.setSettings(settingsView({ first_run_completed: false }));
    renderWithTooltips(OnboardingDialog);
    const dialog = await screen.findByRole("dialog", { name: "Welcome to QuarterMaster" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Set up later" }));
    await waitFor(() => expect(commands.onboardingComplete).toHaveBeenCalledTimes(1));
    const patch = vi.mocked(commands.onboardingComplete).mock.calls[0][0];
    expect(Object.values(patch).every((v) => v === null)).toBe(true);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("walks the three steps and finishes with the detected paths and method", async () => {
    current = settingsView({ first_run_completed: false, game_exe_path: null, save_dir_path: null });
    app.setSettings(current);
    renderWithTooltips(OnboardingDialog);
    const dialog = await screen.findByRole("dialog", { name: "Welcome to QuarterMaster" });
    await within(dialog).findByText("D:\\Steam\\steamapps\\common\\Mud and Blood\\mnb.exe");
    await userEvent.click(within(dialog).getByRole("button", { name: "Next" }));
    expect(within(dialog).getByRole("group", { name: "Workspace mods folder" })).toBeTruthy();
    expect(within(dialog).getByText(/folder for/)).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Next" }));
    const method = within(dialog).getByRole("radiogroup", { name: "Default launch method" });
    expect((within(method).getByRole("radio", { name: /Steam/ }) as HTMLInputElement).checked).toBe(true);
    await userEvent.click(within(dialog).getByRole("button", { name: "Finish" }));
    await waitFor(() => expect(commands.onboardingComplete).toHaveBeenCalledTimes(1));
    expect(vi.mocked(commands.onboardingComplete).mock.calls[0][0]).toMatchObject({
      game_exe_path: "D:\\Steam\\steamapps\\common\\Mud and Blood\\mnb.exe",
      save_dir_path: "C:\\Users\\me\\AppData\\Roaming\\mnb",
      default_launch_method: "steam_url",
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});
