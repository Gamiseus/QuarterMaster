import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { GameStatus, SaveComparison, SaveSlotSummary } from "../../src/lib/bindings";
import { soldier, summary } from "./save-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    savesList: vi.fn(),
    saveDetail: vi.fn(),
    savesCompare: vi.fn(),
    saveActivate: vi.fn(() => ok(null)),
    saveClone: vi.fn(),
    saveBackup: vi.fn(),
    saveRestore: vi.fn(() => ok(null)),
    saveDeleteBackup: vi.fn(() => ok(null)),
    saveRename: vi.fn(() => ok(null)),
    saveCreate: vi.fn((name: string) => ok({ id: name.toLowerCase(), name, created_at: "", last_played_at: null })),
    saveDelete: vi.fn(() => ok(null)),
    saveReset: vi.fn(() => ok(null)),
    saveLockSet: vi.fn(() => ok(null)),
    saveDossierExport: vi.fn(() => ok("Main Campaign dossier.txt")),
    gameSpriteGet: vi.fn(() => ok("data:image/png;base64,AAAA")),
    gameRibbonsGet: vi.fn(() => ok([{ id: 1, name: "Combat", description: "Kill 100 enemies" }])),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { saves } from "../../src/lib/stores/saves.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import CompareDialog from "../../src/screens/saves/CompareDialog.svelte";
import SavesScreen from "../../src/screens/saves/SavesScreen.svelte";
import { renderWithTooltips } from "./harness/render";

const IDLE: GameStatus = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
const SECRET_PATH = "C:\\Users\\someone\\AppData\\QuarterMaster\\saves\\default\\backups\\b1";

function slots(): SaveSlotSummary[] {
  return [
    {
      profile: {
        id: "default",
        name: "Main Campaign",
        created_at: "",
        last_played_at: null,
        active_mods_fingerprint: { gcore: "1.4.0" },
        backups: [
          { id: "b1", timestamp: "2026-11-01T09:00:00+00:00[UTC]", label: "Before the river", path: SECRET_PATH, size_bytes: 40960 },
        ],
      },
      is_active: true,
      tamper_note: null,
    },
    { profile: { id: "ironman", name: "Ironman", created_at: "", last_played_at: null }, is_active: false, tamper_note: null },
  ];
}

beforeEach(() => {
  vi.clearAllMocks();
  toasts.items = [];
  game.status = IDLE;
  game.banner = null;
  app.startupDone = true;
  saves.reset();
  saves.list = slots();
  vi.mocked(commands.savesList).mockImplementation(() => ok(slots()));
  vi.mocked(commands.saveDetail).mockImplementation(() => ok(summary({ day: 14, deployed_squad: [soldier("Doc")] })));
});

describe("saves screen", () => {
  it("shows the dossier and the active badge", async () => {
    renderWithTooltips(SavesScreen);
    await screen.findByText("Campaign day");
    expect(screen.getByText("14")).toBeTruthy();
    const strip = screen.getByRole("listbox", { name: "Save slots" });
    expect(strip.getAttribute("aria-orientation")).toBe("horizontal");
    expect(within(strip).getByText("Active")).toBeTruthy();
    await userEvent.click(screen.getByRole("tab", { name: "Soldiers" }));
    expect(await screen.findByText("Doc")).toBeTruthy();
  });

  it("restore_asks_for_confirmation", async () => {
    renderWithTooltips(SavesScreen);
    await userEvent.click(screen.getByRole("tab", { name: "Backups" }));
    await userEvent.click(await screen.findByRole("button", { name: "Restore" }));
    const dialog = await screen.findByRole("dialog", { name: "Restore this backup?" });
    expect(commands.saveRestore).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
    await waitFor(() => expect(commands.saveRestore).toHaveBeenCalledWith("default", "b1"));
  });

  it("backup_path_not_rendered", async () => {
    renderWithTooltips(SavesScreen);
    await userEvent.click(screen.getByRole("tab", { name: "Backups" }));
    await screen.findByText("Before the river");
    expect(screen.getByText(/40.0 KB$/)).toBeTruthy();
    expect(document.body.innerHTML).not.toContain("AppData");
    expect(document.body.innerHTML).not.toContain("backups\\b1");
  });

  it("backs up with the default label", async () => {
    vi.mocked(commands.saveBackup).mockImplementation(() =>
      ok({ id: "b2", timestamp: "", label: "Manual backup", path: SECRET_PATH, size_bytes: 1 }),
    );
    renderWithTooltips(SavesScreen);
    await userEvent.click(screen.getByRole("tab", { name: "Backups" }));
    await userEvent.click(await screen.findByRole("button", { name: "Back up now" }));
    const dialog = await screen.findByRole("dialog", { name: "Back up Main Campaign" });
    expect((within(dialog).getByRole("textbox", { name: "Label" }) as HTMLInputElement).value).toBe("Manual backup");
    await userEvent.click(within(dialog).getByRole("button", { name: "Back up" }));
    await waitFor(() => expect(commands.saveBackup).toHaveBeenCalledWith("default", "Manual backup"));
  });

  it("empty backups invite a backup", async () => {
    saves.list = slots().map((s) => ({ ...s, profile: { ...s.profile, backups: [] } }));
    renderWithTooltips(SavesScreen);
    await userEvent.click(screen.getByRole("tab", { name: "Backups" }));
    expect(await screen.findByText("No backups yet.")).toBeTruthy();
  });

  it("compare_dialog_shows_deltas_and_mod_diff", async () => {
    const cmp = {
      ao_a: "Normandy", ao_b: "Ardennes", day_a: 14, day_b: 20, day_delta: 6, tp_a: 0, tp_b: 0, tp_delta: 0, rank_a: 3,
      rank_b: 4, rank_delta: 1, experience_a: 100, experience_b: 250, experience_delta: 150, campaign_kills_a: 10,
      campaign_kills_b: 4, campaign_kills_delta: -6, campaign_casualties_a: 0, campaign_casualties_b: 0,
      campaign_casualties_delta: 0, classic_max_wave_a: 0, classic_max_wave_b: 0, classic_max_wave_delta: 0,
      classic_kills_delta: 0, soldiers_only_in_a: ["Kid"], soldiers_only_in_b: ["Ace"], added_soldiers: ["Ace"],
      lost_soldiers: ["Kid"], promoted_soldiers: ["Doc (Rank 2 -> 3, Kills 4 -> 9)"], added_mods: [], removed_mods: [],
    } satisfies SaveComparison;
    vi.mocked(commands.savesCompare).mockImplementation(() => ok(cmp));
    saves.list = [
      saves.list![0],
      { ...saves.list![1], profile: { ...saves.list![1].profile, active_mods_fingerprint: { gcore: "1.5.0", hud: "2.0.1" } } },
    ];
    renderWithTooltips(CompareDialog, { open: true, a: "default", b: "ironman" });
    const dialog = await screen.findByRole("dialog", { name: "Main Campaign and Ironman" });
    expect(commands.savesCompare).toHaveBeenCalledWith("default", "ironman");
    const day = await within(dialog).findByRole("row", { name: /Campaign day/ });
    expect(within(day).getByText("+6")).toBeTruthy();
    expect(within(within(dialog).getByRole("row", { name: /Kills/ })).getByText("-6")).toBeTruthy();
    expect(within(dialog).getByText("Ace")).toBeTruthy();
    expect(within(dialog).getByText("Doc (Rank 2 -> 3, Kills 4 -> 9)")).toBeTruthy();
    expect(within(dialog).getByText("hud 2.0.1")).toBeTruthy();
    expect(within(dialog).getByText("gcore 1.4.0 to 1.5.0")).toBeTruthy();
  });

  it("strip_keyboard_moves_selection", async () => {
    renderWithTooltips(SavesScreen);
    const first = screen.getByRole("option", { name: /Main Campaign/ });
    expect(first.getAttribute("aria-selected")).toBe("true");
    first.focus();
    await userEvent.keyboard("{ArrowRight}");
    const second = screen.getByRole("option", { name: /Ironman/ });
    await waitFor(() => expect(second.getAttribute("aria-selected")).toBe("true"));
    expect(document.activeElement).toBe(second);
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(first.getAttribute("aria-selected")).toBe("true"));
  });

  it("delete_disabled_for_active_with_reason", async () => {
    renderWithTooltips(SavesScreen);
    screen.getByRole("button", { name: "More slot actions" }).focus();
    await userEvent.keyboard("{Enter}");
    const item = await waitFor(() => {
      const found = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
        (el) => el.querySelector(".qm-menu-label")?.textContent === "Delete...",
      );
      expect(found).toBeTruthy();
      return found as HTMLElement;
    });
    expect(item.hasAttribute("data-disabled")).toBe(true);
    expect(item.textContent).toContain("Switch to another slot before deleting this one.");
  });

  it("the built-in slot offers only its own actions", async () => {
    saves.list = [
      ...slots(),
      {
        profile: { id: "vanilla", name: "Vanilla", created_at: "", last_played_at: null, builtin: true, locked_vanilla: true },
        is_active: false,
        tamper_note: null,
      },
    ];
    vi.mocked(commands.savesList).mockImplementation(() => ok(saves.list ?? []));
    renderWithTooltips(SavesScreen);
    await userEvent.click(screen.getByRole("option", { name: /^Vanilla/ }));
    const header = await screen.findByRole("heading", { level: 2, name: "Vanilla" });
    const panel = header.closest(".slot-detail") as HTMLElement;
    expect(within(panel).getByText("Built in")).toBeTruthy();
    expect(within(panel).getByRole("button", { name: "Back up now" })).toBeTruthy();
    for (const name of ["Clone...", "Unlock", "Lock as vanilla"]) expect(within(panel).queryByRole("button", { name })).toBeNull();
  });

  it("ribbons_render_sprites_lazily", async () => {
    vi.mocked(commands.saveDetail).mockImplementation(() => ok(summary({ day: 3, ribbons: [1, 7] })));
    renderWithTooltips(SavesScreen);
    await screen.findByText("Campaign day");
    expect(commands.gameSpriteGet).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("tab", { name: "Ribbons" }));
    const grid = await screen.findByRole("list", { name: "Ribbons" });
    await waitFor(() => expect(commands.gameSpriteGet).toHaveBeenCalledWith("ribbon", 1));
    expect(commands.gameSpriteGet).toHaveBeenCalledWith("ribbon", 7);
    // Names from the game where it has them, "Ribbon <N>" otherwise.
    expect(within(grid).getByText("Combat")).toBeTruthy();
    expect(within(grid).getByText("Ribbon 7")).toBeTruthy();
    await waitFor(() => expect(grid.querySelectorAll("img")).toHaveLength(2));
  });

  it("shows the tamper note", async () => {
    saves.list = slots().map((s, i) => (i === 0 ? { ...s, tamper_note: "The save file lost its modded stamp; it stays marked as modded." } : s));
    renderWithTooltips(SavesScreen);
    expect(await screen.findByRole("note")).toBeTruthy();
  });
});
