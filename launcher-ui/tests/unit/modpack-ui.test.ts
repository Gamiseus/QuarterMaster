import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: string, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });

const PREVIEW = {
  name: "Night Ops",
  description: "Night missions.",
  mods: [
    { id: "gcore", name: "GCore", version: "1.4.0", source: "installed", other_version: null, skipped: null },
    {
      id: "night-ops",
      name: "Night Ops",
      version: "0.4.0",
      source: "bundled",
      other_version: null,
      skipped: "needs QuarterMaster 9.0.0 (this is 2.5.0)",
    },
    { id: "hud", name: "Better HUD", version: "2.0.0", source: "download", other_version: null, skipped: null },
    { id: "fog", name: "Fog of War", version: "1.0.0", source: "missing", other_version: null, skipped: null },
  ],
};

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    modpackInspect: vi.fn(),
    modpackImport: vi.fn(() => ok(91)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { jobs } from "../../src/lib/stores/jobs.svelte";
import { saves } from "../../src/lib/stores/saves.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import ModpackDialog from "../../src/screens/profiles/ModpackDialog.svelte";
import { renderWithTooltips } from "./harness/render";

beforeEach(() => {
  vi.clearAllMocks();
  toasts.items = [];
  jobs.list = [];
  app.startupDone = true;
  game.status = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
  saves.reset();
  saves.list = [
    { profile: { id: "default", name: "Main Campaign", created_at: "", last_played_at: null }, is_active: true, tamper_note: null },
    { profile: { id: "vanilla", name: "Vanilla", created_at: "", last_played_at: null, builtin: true }, is_active: false, tamper_note: null },
  ];
  vi.mocked(commands.modpackInspect).mockImplementation(() => ok(PREVIEW) as never);
});

describe("modpack dialog", () => {
  it("previews the mods, their state and the save slot choice", async () => {
    renderWithTooltips(ModpackDialog, { open: true, path: "C:\\Packs\\night.qmpack" });
    const list = await screen.findByRole("list", { name: "Mods in this modpack" });
    expect(commands.modpackInspect).toHaveBeenCalledWith("C:\\Packs\\night.qmpack");
    const row = (name: string) => within(list).getByText(name).closest("li") as HTMLElement;
    expect(within(row("GCore")).getByText("Installed")).toBeTruthy();
    expect(within(row("Night Ops")).getByText("In the pack")).toBeTruthy();
    expect(within(row("Better HUD")).getByText("Download")).toBeTruthy();
    expect(within(row("Fog of War")).getByText("Missing")).toBeTruthy();
    expect(screen.getByText(/One mod is downloaded from Browse/)).toBeTruthy();
    // A mod this QuarterMaster would skip is named before anything is imported.
    expect(screen.getByText("Night Ops needs QuarterMaster 9.0.0 (this is 2.5.0), so the game would skip it. It is imported all the same.")).toBeTruthy();
    expect(screen.getByText(/One mod is not installed, not in Browse and not carried along/)).toBeTruthy();
    expect((screen.getByRole("textbox", { name: "Profile name" }) as HTMLInputElement).value).toBe("Night Ops");
    expect(screen.getByRole("combobox", { name: /Save slot/ }).textContent).toContain("New slot on first launch");
  });

  it("imports as one tracked job with a new slot by default", async () => {
    renderWithTooltips(ModpackDialog, { open: true, path: "C:\\Packs\\night.qmpack" });
    await screen.findByRole("list", { name: "Mods in this modpack" });
    await userEvent.click(screen.getByRole("button", { name: "Import" }));
    await waitFor(() => expect(commands.modpackImport).toHaveBeenCalledWith("C:\\Packs\\night.qmpack", "Night Ops", null));
    jobs.handle({ type: "job_finished", id: 91, kind: "modpack_import", output: "night-ops", error: null });
    await waitFor(() => expect(toasts.items.at(-1)?.message).toBe('Imported the modpack "Night Ops".'));
  });

  it("shows an unreadable file in the dialog", async () => {
    vi.mocked(commands.modpackInspect).mockImplementation(() => err("invalid_input", "This is not a QuarterMaster modpack.") as never);
    renderWithTooltips(ModpackDialog, { open: true, path: "C:\\Packs\\bad.qmpack" });
    expect(await screen.findByRole("alert")).toHaveProperty("textContent", "This is not a QuarterMaster modpack.");
    expect(toasts.items).toEqual([]);
    expect((screen.getByRole("button", { name: "Import" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("import is off while the game runs", async () => {
    game.status = { stage: { stage: "running", pid: 1 }, profile_id: "p", is_modded: true };
    renderWithTooltips(ModpackDialog, { open: true, path: "C:\\Packs\\night.qmpack" });
    await screen.findByRole("list", { name: "Mods in this modpack" });
    expect((screen.getByRole("button", { name: "Import" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
