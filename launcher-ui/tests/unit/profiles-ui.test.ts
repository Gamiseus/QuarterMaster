import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { ModProfile, ProfileSummary, SwitchPreview } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

function doc(id: string, overrides: Partial<ModProfile> = {}): ModProfile {
  return {
    id,
    name: id.toUpperCase(),
    created_at: "",
    updated_at: "",
    enabled_mods: [],
    linked_save_profile_id: "s1",
    ...overrides,
  };
}

const SIM_EMPTY = vi.hoisted(() => ({
  total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [],
}));

const preview: SwitchPreview = {
  added_mods: ["alpha"],
  removed_mods: ["beta"],
  diff: { profile_a_id: "p1", profile_b_id: "p2", only_in_a: ["beta"], only_in_b: ["alpha"], priority_diffs: [], setting_diffs: [] },
  save_compatibility: {
    is_safe: false,
    missing_mods_from_save: [],
    is_tainting_vanilla_save: false,
    warning_message: "This save needs Beta.",
  },
};

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    profileGet: vi.fn((id: string) => ok(doc(id))),
    profilePreviewSwitch: vi.fn(() => ok(preview)),
    profileActivate: vi.fn((id: string) => ok(doc(id))),
    profileCreate: vi.fn((req: { name: string }) => ok(doc("new", { name: req.name }))),
    profileRename: vi.fn((id: string, name: string) => ok(doc(id, { name }))),
    profileClone: vi.fn((_id: string, name: string) => ok(doc("clone", { name }))),
    profileDelete: vi.fn(() => ok(null)),
    profileExportCode: vi.fn(() => ok({ code: "QM2-abc", left_out: [] as string[] })),
    profileCodeInspect: vi.fn(() =>
      ok({
        name: "From pack",
        description: "",
        mods: [
          { id: "gcore", name: "GCore", version: "1.4.0", source: "installed", other_version: null, skipped: null },
          { id: "hud", name: "Better HUD", version: "2.0.0", source: "download", other_version: "2.1.0" },
          { id: "fog", name: "Fog of War", version: "1.0.0", source: "missing", other_version: null, skipped: null },
        ],
      }),
    ),
    profileImportCode: vi.fn(() => ok(92)),
    profileDiff: vi.fn((a: string, b: string) =>
      ok({ profile_a_id: a, profile_b_id: b, only_in_a: ["alpha"], only_in_b: [], priority_diffs: [["beta", 10, 20]], setting_diffs: [] }),
    ),
    profileUpdate: vi.fn((id: string) => ok(doc(id))),
    loadOrderGet: vi.fn(() =>
      ok({ status: "ready", data: { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" } }),
    ),
    simulationGet: vi.fn(() => ok({ status: "ready", data: SIM_EMPTY })),
    gameLaunch: vi.fn(() =>
      ok({ stage: { stage: "deploying" }, profile_id: "p1", is_modded: false }),
    ),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { jobs } from "../../src/lib/stores/jobs.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { prelaunch } from "../../src/lib/stores/prelaunch.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { saves } from "../../src/lib/stores/saves.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import BlockingBanner from "../../src/components/BlockingBanner.svelte";
import ManageProfilesDialog from "../../src/screens/profiles/ManageProfilesDialog.svelte";
import ProfilePicker from "../../src/screens/profiles/ProfilePicker.svelte";
import ShareCodeDialog from "../../src/screens/profiles/ShareCodeDialog.svelte";
import { slug } from "../../src/lib/slug";
import ProfilesHarness from "./harness/ProfilesHarness.svelte";
import { renderWithTooltips } from "./harness/render";

/** Marks the active profile as the built-in Vanilla profile (or not). */
function setVanillaActive(on: boolean): void {
  profiles.list = profiles.list.map((p) => (p.is_active ? { ...p, is_builtin: on } : p));
}

function summary(id: string, active: boolean, count: number): ProfileSummary {
  return { id, name: id.toUpperCase(), description: "", enabled_count: count, is_active: active, linked_save_profile_id: "s1", updated_at: "", is_builtin: false };
}

const IDLE = { stage: { stage: "idle" as const }, profile_id: null, is_modded: false };

beforeEach(() => {
  vi.clearAllMocks();
  app.startupDone = true;
  prelaunch.open = false;
  game.status = IDLE;
  profiles.list = [summary("p1", true, 1), summary("p2", false, 3)];
  profiles.active = doc("p1");
  saves.list = [
    { profile: { id: "s1", name: "Main Campaign", created_at: "", last_played_at: null }, is_active: true, tamper_note: null },
    { profile: { id: "s2", name: "Ironman", created_at: "", last_played_at: null }, is_active: false, tamper_note: null },
  ];
  mods.list = { status: "ready", data: [mod("alpha", { name: "Alpha" }), mod("beta", { name: "Beta" })] };
  // A ready resolution with no errors and a ready simulation: a modded launch is allowed.
  loadOrder.resolution = {
    status: "ready",
    data: { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" },
  };
  loadOrder.simulation = { status: "ready", data: SIM_EMPTY };
});

async function openPicker(name = "Profile: P1") {
  screen.getByRole("button", { name }).focus();
  await userEvent.keyboard("{Enter}");
  await screen.findByRole("menu", { hidden: true });
}

// The menu stays hidden in jsdom (no popper layout), so look items up by their label.
async function pickerItem(label: string): Promise<HTMLElement> {
  return waitFor(() => {
    const item = Array.from(document.querySelectorAll<HTMLElement>('[role^="menuitem"]')).find(
      (el) => el.querySelector(".qm-menu-label")?.textContent === label,
    );
    expect(item).toBeTruthy();
    return item as HTMLElement;
  });
}

describe("slug", () => {
  it("lowercases and replaces other characters with dashes", () => {
    expect(slug("My Run 2")).toBe("my-run-2");
    expect(slug("a_b-C.d")).toBe("a_b-c-d");
  });

  it("collapses dash runs, trims the ends and can come out empty", () => {
    expect(slug("!Run!")).toBe("run");
    expect(slug("a  --  b")).toBe("a-b");
    expect(slug("日本語")).toBe("");
  });
});

describe("ProfilePicker", () => {
  it("lists profiles with mod counts and linked saves, checks the active one and offers the footer entries", async () => {
    renderWithTooltips(ProfilePicker);
    expect(screen.getByTestId("profile-name").textContent).toBe("P1");
    await openPicker();
    const p1 = await pickerItem("P1");
    const p2 = await pickerItem("P2");
    expect(p1.getAttribute("aria-checked")).toBe("true");
    expect(p2.getAttribute("aria-checked")).toBe("false");
    expect(p1.querySelector(".qm-menu-desc")?.textContent).toBe("1 mod, Main Campaign");
    expect(p2.querySelector(".qm-menu-desc")?.textContent).toBe("3 mods, Main Campaign");
  });

  it("disables switching, creating and importing until startup is done", async () => {
    app.startupDone = false;
    renderWithTooltips(ProfilePicker);
    await openPicker();
    for (const label of ["P2", "New profile", "Import share code"]) {
      expect((await pickerItem(label)).getAttribute("aria-disabled")).toBe("true");
    }
    expect((await pickerItem("Manage profiles")).getAttribute("aria-disabled")).not.toBe("true");
  });

  it("switch_keeps_launch_gated_until_new_resolution", async () => {
    let resolve!: (v: unknown) => void;
    vi.mocked(commands.loadOrderGet).mockImplementationOnce(() => new Promise((r) => (resolve = r)) as never);
    renderWithTooltips(ProfilesHarness);
    const launch = () => screen.getByTestId("launch-button") as HTMLButtonElement;
    expect(launch().disabled).toBe(false);
    await openPicker();
    await userEvent.click(await pickerItem("P2"));
    const dialog = await screen.findByRole("dialog", { name: "Switch profile" });
    await within(dialog).findByText("Alpha");
    await userEvent.click(within(dialog).getByRole("button", { name: "Switch profile" }));
    await waitFor(() => expect(commands.profileActivate).toHaveBeenCalledWith("p2"));
    // The old profile's resolution must not let a launch through before the new one lands.
    await waitFor(() => expect(commands.loadOrderGet).toHaveBeenCalled());
    expect(launch().disabled).toBe(true);
    resolve({ status: "ok", data: { status: "ready", data: { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" } } });
    await waitFor(() => expect(launch().disabled).toBe(false));
  });

  it("cancelling the preview does not activate", async () => {
    renderWithTooltips(ProfilePicker);
    await openPicker();
    await userEvent.click(await pickerItem("P2"));
    const dialog = await screen.findByRole("dialog", { name: "Switch profile" });
    await within(dialog).findByText("Alpha");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(commands.profileActivate).not.toHaveBeenCalled();
  });

  it("picker_vanilla_activates_vanilla_profile", async () => {
    profiles.list = [...profiles.list, { ...summary("vanilla", false, 0), name: "Vanilla", is_builtin: true }];
    renderWithTooltips(ProfilesHarness);
    await openPicker();
    // The built-in profile is listed once, as the Vanilla entry, not among the user's profiles.
    await pickerItem("Vanilla");
    const labels = Array.from(document.querySelectorAll(".qm-menu-label")).map((el) => el.textContent);
    expect(labels.filter((l) => l === "Vanilla")).toHaveLength(1);
    await userEvent.click(await pickerItem("Vanilla"));
    const dialog = await screen.findByRole("dialog", { name: "Switch profile" });
    expect(commands.profilePreviewSwitch).toHaveBeenCalledWith("vanilla");
    await userEvent.click(within(dialog).getByRole("button", { name: /Switch/ }));
    await waitFor(() => expect(commands.profileActivate).toHaveBeenCalledExactlyOnceWith("vanilla"));
  });

  it("the Vanilla profile skips the error gate", async () => {
    loadOrder.resolution = {
      status: "ready",
      data: {
        ordered_mods: [],
        diagnostics: [{ severity: "error", mod_id: "m", kind: "k", message: "Broken", related_mod_id: null }],
        has_cycles: false,
        cycle_paths: [],
        rule_hierarchy: "",
      },
    };
    setVanillaActive(true);
    await prelaunch.request();
    expect(prelaunch.open).toBe(false);
    expect(commands.gameLaunch).toHaveBeenCalledWith({ profile_id: "p1", method: null });
  });

  it("hides the banner Review action for the Vanilla profile", async () => {
    loadOrder.resolution = {
      status: "ready",
      data: {
        ordered_mods: [],
        diagnostics: [{ severity: "error", mod_id: "m", kind: "k", message: "Broken", related_mod_id: null }],
        has_cycles: false,
        cycle_paths: [],
        rule_hierarchy: "",
      },
    };
    const { unmount } = renderWithTooltips(BlockingBanner);
    expect(screen.getByRole("button", { name: "Review" })).toBeTruthy();
    unmount();
    setVanillaActive(true);
    renderWithTooltips(BlockingBanner);
    expect(screen.getByRole("alert").textContent).toContain("Broken");
    expect(screen.queryByRole("button", { name: "Review" })).toBeNull();
  });

  it("creates a new profile from a name", async () => {
    renderWithTooltips(ProfilePicker);
    await openPicker();
    await userEvent.click(await pickerItem("New profile"));
    const dialog = await screen.findByRole("dialog", { name: "New profile" });
    await userEvent.type(within(dialog).getByLabelText("Profile name"), "Fresh start");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(commands.profileCreate).toHaveBeenCalledWith({
        name: "Fresh start",
        id: null,
        clone_from: null,
        linked_save_profile_id: null,
        description: null,
      }),
    );
  });
});

describe("ManageProfilesDialog", () => {
  it("disables delete for the active profile with the exact reason", async () => {
    renderWithTooltips(ManageProfilesDialog, { open: true });
    const del = (await screen.findByRole("button", { name: "Delete" })) as HTMLButtonElement;
    expect(del.disabled).toBe(true);
    expect(del.getAttribute("aria-description")).toBe("Switch to another profile before deleting this one.");
    expect(screen.getByText("Switch to another profile before deleting this one.")).toBeTruthy();

    await userEvent.click(screen.getByRole("button", { name: /^P2/ }));
    await waitFor(() => expect((screen.getByRole("button", { name: "Delete" }) as HTMLButtonElement).disabled).toBe(false));
    expect(screen.queryByText("Switch to another profile before deleting this one.")).toBeNull();
  });

  it("saves launch args '-a -b' as an array via profileUpdate", async () => {
    renderWithTooltips(ManageProfilesDialog, { open: true });
    const field = await screen.findByLabelText("Launch arguments");
    await userEvent.type(field, "-a -b");
    await userEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() =>
      expect(commands.profileUpdate).toHaveBeenCalledExactlyOnceWith("p1", {
        launch_method: "default",
        custom_launch_args: ["-a", "-b"],
        linked_save_profile_id: null,
      }),
    );
  });

  it("renames, and clones after prompting for a name", async () => {
    renderWithTooltips(ManageProfilesDialog, { open: true });
    const nameField = await screen.findByLabelText("Profile name");
    await userEvent.clear(nameField);
    await userEvent.type(nameField, "Renamed");
    await userEvent.click(screen.getByRole("button", { name: "Rename" }));
    await waitFor(() => expect(commands.profileRename).toHaveBeenCalledExactlyOnceWith("p1", "Renamed"));

    await userEvent.click(await screen.findByRole("button", { name: "Clone" }));
    const copyName = await screen.findByLabelText("Name for the copy");
    await userEvent.clear(copyName);
    await userEvent.type(copyName, "Second");
    await userEvent.click(screen.getByRole("button", { name: "Create copy" }));
    await waitFor(() => expect(commands.profileClone).toHaveBeenCalledExactlyOnceWith("p1", "Second"));
  });

  it("deletes an inactive profile only after confirming", async () => {
    renderWithTooltips(ManageProfilesDialog, { open: true });
    await userEvent.click(await screen.findByRole("button", { name: /^P2/ }));
    await waitFor(() => expect((screen.getByRole("button", { name: "Delete" }) as HTMLButtonElement).disabled).toBe(false));
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(commands.profileDelete).not.toHaveBeenCalled();
    await userEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await waitFor(() => expect(commands.profileDelete).toHaveBeenCalledExactlyOnceWith("p2"));
  });

  it("copies the share code to the clipboard", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    renderWithTooltips(ManageProfilesDialog, { open: true });
    await userEvent.click(await screen.findByRole("button", { name: "Copy share code" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledExactlyOnceWith("QM2-abc"));
    expect(commands.profileExportCode).toHaveBeenCalledWith("p1");
    expect(screen.queryByRole("dialog", { name: "Share code" })).toBeNull();
  });

  it("names the mods a share code can't bring", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    vi.mocked(commands.profileExportCode).mockImplementationOnce(() => ok({ code: "QM2-abc", left_out: ["Local Mod"] }) as never);
    renderWithTooltips(ManageProfilesDialog, { open: true });
    await userEvent.click(await screen.findByRole("button", { name: "Copy share code" }));
    const dialog = await screen.findByRole("dialog", { name: "Share code" });
    expect(within(dialog).getByRole("note").textContent).toContain("Local Mod");
    expect(writeText).toHaveBeenCalledExactlyOnceWith("QM2-abc");
  });

  it("saves the Steam launch method as steam_url", async () => {
    renderWithTooltips(ManageProfilesDialog, { open: true });
    // jsdom lacks pointer capture and scrolling, which the select list probes.
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
    const trigger = await screen.findByRole("combobox", { name: /Start the game with/ });
    await waitFor(() => expect(trigger.hasAttribute("data-disabled")).toBe(false));
    await userEvent.click(trigger);
    // The list is never laid out in jsdom, so role names are empty; match on the item text.
    const steam = await waitFor(() => {
      const found = Array.from(document.querySelectorAll<HTMLElement>('[role="option"]')).find((el) => el.textContent?.trim() === "Steam");
      expect(found).toBeTruthy();
      return found as HTMLElement;
    });
    await userEvent.click(steam);
    await userEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() =>
      expect(commands.profileUpdate).toHaveBeenCalledExactlyOnceWith("p1", {
        launch_method: "steam_url",
        custom_launch_args: [],
        linked_save_profile_id: null,
      }),
    );
  });

  it("opens the export dialog with the code when the clipboard write fails", async () => {
    const writeText = vi.fn(() => Promise.reject(new Error("denied")));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    renderWithTooltips(ManageProfilesDialog, { open: true });
    await userEvent.click(await screen.findByRole("button", { name: "Copy share code" }));
    const dialog = await screen.findByRole("dialog", { name: "Share code" });
    expect((within(dialog).getByLabelText("Share code") as HTMLInputElement).value).toBe("QM2-abc");
  });

  it("disables edits until startup is done", async () => {
    app.startupDone = false;
    renderWithTooltips(ManageProfilesDialog, { open: true });
    const args = (await screen.findByLabelText("Launch arguments")) as HTMLInputElement;
    expect(args.disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Clone" }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("ShareCodeDialog import", () => {
  it("previews where each mod comes from, then imports as one tracked job", async () => {
    toasts.items = [];
    renderWithTooltips(ShareCodeDialog, { open: true, mode: "import" });
    const button = (await screen.findByRole("button", { name: "Import" })) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    await userEvent.type(screen.getByLabelText("Share code"), "QM2-abc");
    const list = await screen.findByRole("list", { name: "Mods in this profile" });
    expect(commands.profileCodeInspect).toHaveBeenLastCalledWith("QM2-abc");
    const row = (name: string) => within(list).getByText(name).closest("li") as HTMLElement;
    expect(within(row("GCore")).getByText("Installed")).toBeTruthy();
    expect(within(row("Better HUD")).getByText("Download")).toBeTruthy();
    expect(within(row("Better HUD")).getByText("2.1.0")).toBeTruthy();
    expect(within(row("Fog of War")).getByText("Missing")).toBeTruthy();
    expect(screen.getByText(/Better HUD gets 2\.1\.0 in place of 2\.0\.0/)).toBeTruthy();
    expect((screen.getByRole("textbox", { name: "Profile name" }) as HTMLInputElement).value).toBe("From pack");
    await userEvent.clear(screen.getByRole("textbox", { name: "Profile name" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Profile name" }), "My Run 2");
    await userEvent.click(button);
    await waitFor(() => expect(commands.profileImportCode).toHaveBeenCalledExactlyOnceWith("QM2-abc", "My Run 2", null));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    jobs.handle({ type: "job_finished", id: 92, kind: "modpack_import", output: "my-run-2", error: null });
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe("Imported My Run 2. Switch to it from the profile menu."));
  });

  it("shows a code that can't be read in the dialog and keeps Import off", async () => {
    vi.mocked(commands.profileCodeInspect).mockImplementationOnce(
      () => Promise.resolve({ status: "error", error: { kind: "invalid_input", message: "This share code could not be read.", details: null } }) as never,
    );
    toasts.items = [];
    renderWithTooltips(ShareCodeDialog, { open: true, mode: "import" });
    await userEvent.type(await screen.findByLabelText("Share code"), "QM2-x");
    expect(await screen.findByRole("alert")).toHaveProperty("textContent", "This share code could not be read.");
    expect(toasts.items).toEqual([]);
    expect((screen.getByRole("button", { name: "Import" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("keeps Import off without a profile name", async () => {
    renderWithTooltips(ShareCodeDialog, { open: true, mode: "import" });
    await userEvent.type(await screen.findByLabelText("Share code"), "QM2-abc");
    await screen.findByRole("list", { name: "Mods in this profile" });
    await userEvent.clear(screen.getByRole("textbox", { name: "Profile name" }));
    expect((screen.getByRole("button", { name: "Import" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("no_per_profile_console_switch", async () => {
    renderWithTooltips(ManageProfilesDialog, { open: true });
    await screen.findByLabelText("Launch arguments");
    expect(screen.queryByRole("switch", { name: /console/i })).toBeNull();
    expect(screen.getByText(/The console window is one setting for all profiles/)).toBeTruthy();
  });

  it("vanilla_profile_controls_disabled_with_reason", async () => {
    profiles.list = [...profiles.list, { ...summary("vanilla", false, 0), name: "Vanilla", is_builtin: true }];
    vi.mocked(commands.profileGet).mockImplementation((id: string) => ok(doc(id, { linked_save_profile_id: "vanilla" })) as never);
    saves.list = [...(saves.list ?? []), { profile: { id: "vanilla", name: "Vanilla", created_at: "", last_played_at: null }, is_active: false, tamper_note: null }];
    renderWithTooltips(ManageProfilesDialog, { open: true });
    await screen.findByLabelText("Launch arguments");
    await userEvent.click(screen.getByRole("button", { name: /^Vanilla/ }));
    expect(await screen.findByText("The Vanilla profile is built in and never loads mods.")).toBeTruthy();
    for (const name of ["Rename", "Save settings", "Clone", "Delete"]) {
      expect((screen.getByRole("button", { name }) as HTMLButtonElement).disabled, name).toBe(true);
    }
    expect((screen.getByLabelText("Profile name") as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByRole("button", { name: "Clone" }).getAttribute("aria-description")).toBe(
      "The Vanilla profile is built in and never loads mods.",
    );
  });

  it("new_slot_on_first_launch_option", async () => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
    saves.list = [
      ...(saves.list ?? []),
      { profile: { id: "vanilla", name: "Vanilla", created_at: "", last_played_at: null, builtin: true }, is_active: false, tamper_note: null },
    ];
    renderWithTooltips(ManageProfilesDialog, { open: true });
    const trigger = await screen.findByRole("combobox", { name: /Save slot/ });
    await waitFor(() => expect(trigger.hasAttribute("data-disabled")).toBe(false));
    await userEvent.click(trigger);
    const options = await waitFor(() => {
      const found = Array.from(document.querySelectorAll<HTMLElement>('[role="option"]')).map((el) => el.textContent?.trim());
      expect(found.length).toBeGreaterThan(0);
      return found;
    });
    // The Vanilla slot is never offered to another profile; a fresh slot is.
    expect(options).not.toContain("Vanilla");
    expect(options).toContain("New slot on first launch");
    const fresh = Array.from(document.querySelectorAll<HTMLElement>('[role="option"]')).find((el) => el.textContent?.trim() === "New slot on first launch")!;
    await userEvent.click(fresh);
    await userEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() =>
      expect(commands.profileUpdate).toHaveBeenCalledWith("p1", expect.objectContaining({ linked_save_profile_id: "" })),
    );
  });

  it("compare_dialog_sections", async () => {
    renderWithTooltips(ManageProfilesDialog, { open: true });
    await userEvent.click(await screen.findByRole("button", { name: "Compare..." }));
    const dialog = await screen.findByRole("dialog", { name: "Compare profiles" });
    await waitFor(() => expect(commands.profileDiff).toHaveBeenCalledWith("p1", "p2"));
    expect(await within(dialog).findByRole("list", { name: "Mods only in P1" })).toBeTruthy();
    expect(within(dialog).getByText("Alpha")).toBeTruthy();
    // An empty list of mods says so; a kind of difference with nothing in it takes one line.
    expect(within(dialog).getAllByText("None.")).toHaveLength(1);
    expect(within(dialog).getByText("No setting differences.")).toBeTruthy();
    expect(within(dialog).queryByRole("heading", { name: "Setting differences" })).toBeNull();
    const prio = within(dialog).getByRole("list", { name: "Priority differences" });
    expect(within(prio).getByText("Beta")).toBeTruthy();
    expect(within(prio).getByText("10 / 20")).toBeTruthy();
  });
});
