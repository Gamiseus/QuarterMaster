import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { JournalUndoPreview, JournalView, PreviewImpact } from "../../src/lib/bindings";
import { view } from "./fix-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    fixesList: vi.fn(),
    fixJournalUndo: vi.fn(),
    fixJournalUndoPreview: vi.fn(),
  },
}));

import { commands } from "../../src/lib/bindings";
import { canUndo, choiceImpact, impactSummary } from "../../src/lib/patches/journal";
import { fixes } from "../../src/lib/stores/fixes.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import JournalUndoDialog from "../../src/screens/mods/patches/JournalUndoDialog.svelte";
import { renderWithTooltips } from "./harness/render";

const impact = (over: Partial<PreviewImpact> = {}): PreviewImpact => ({
  files_changed: [], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: false,
  stack_changes: [], ...over,
});

const LABEL = 'Saved as compatibility patch "Targeting fix"';
const TITLE = 'Undo "Saved as compatibility patch Targeting fix"?';
const step: JournalView = { index: 2, at: "2026-11-09T10:00:00Z", op: "compat_export", label: LABEL, removed: 1, added: 0 };

function clashing(over: Partial<JournalUndoPreview> = {}): JournalUndoPreview {
  return {
    op: "compat_export", label: LABEL, restores: ["Run Targeting before Target picker"], turns_off_mods: ["Targeting fix"],
    clashes: [
      {
        restored_fix_id: "fx_old", restored_label: "Run Targeting before Target picker", newer_fix_id: "fx_new", newer_label: "Run Targeting after Target picker",
        slot: "order", patch_id: "ai-targeting",
      },
    ],
    impact_keep: impact(),
    impact_pause: impact({ files_changed: ["scripts/ai.lua"] }),
    ...over,
  };
}

async function open(preview: JournalUndoPreview) {
  const user = userEvent.setup();
  vi.mocked(commands.fixesList).mockImplementation(() => ok(view([], { journal: [step] })));
  vi.mocked(commands.fixJournalUndoPreview).mockImplementation(() => ok(preview));
  vi.mocked(commands.fixJournalUndo).mockImplementation(() => ok(null));
  renderWithTooltips(JournalUndoDialog);
  await fixes.askJournalUndo(step.at);
  const dialog = await screen.findByRole("dialog", { name: TITLE });
  return { user, dialog };
}

beforeEach(() => {
  vi.clearAllMocks();
  fixes.reset();
  toasts.items = [];
  profiles.active = { id: "p1", name: "Main", created_at: "", updated_at: "", enabled_mods: [], separators: [], mod_priorities: {}, notices_seen: ["fixes_import_v1"] };
});

afterEach(() => vi.restoreAllMocks());

describe("journal undo texts", () => {
  it("sums up an impact in one line", () => {
    expect(impactSummary(null)).toBe("The game code check is not ready yet.");
    expect(impactSummary(impact())).toBe("The game code does not change.");
    expect(impactSummary(impact({ files_changed: ["main.lua"] }))).toBe("Changes 1 file: main.lua.");
    expect(impactSummary(impact({ breaks_file: true, compile_errors_new: ["main.lua"] }))).toBe("Would stop main.lua from compiling.");
  });

  it("the accessible summary carries what the hidden notes show, the faction warning included", () => {
    const red = { mod_id: "redarmy", faction_id: "red", name: "Red Army" };
    const switched = impact({ faction_changes: [{ side: "allied", before: red, after: null }] });
    expect(impactSummary(switched, (id) => (id === "redarmy" ? "Red Army Mod" : id))).toBe(
      "The Allies would play as the game's own Allies instead of Red Army (from Red Army Mod). Switching factions resets that side's unlocks in your save.",
    );
    expect(
      impactSummary(
        impact({
          patch_changes: [
            { patch_id: "p1", mod_id: "m", target_file: "main.lua", before: "applied", after: "zero_matches", before_matches: 1, after_matches: 0 },
          ],
        }),
        undefined,
        () => "Targeting",
      ),
    ).toBe("Also: Targeting no longer finds its line.");
    const stack = { site: { context: "x", ordinal: 1 }, side: "after", file: "main.lua", line: 3, before: [], after: [] };
    expect(impactSummary(impact({ stack_changes: [stack] as unknown as PreviewImpact["stack_changes"], compile_errors_fixed: ["ai.lua"] }))).toBe(
      "Makes ai.lua compile again. Changes the order at 1 shared line.",
    );
  });

  it("needs a choice only when newer fixes clash", () => {
    const p = clashing();
    expect(canUndo(null, false, null)).toBe(false);
    expect(canUndo(null, true, null)).toBe(true);
    expect(canUndo(p, false, null)).toBe(false);
    expect(canUndo(p, false, "restore_paused")).toBe(true);
    expect(canUndo({ ...p, clashes: [] }, false, null)).toBe(true);
    expect(choiceImpact(p, "pause_newer")).toBe(p.impact_pause);
    expect(choiceImpact(p, "restore_paused")).toBe(p.impact_keep);
    expect(choiceImpact(p, null)).toBeNull();
    expect(choiceImpact({ ...p, clashes: [] }, null)).toBe(p.impact_keep);
  });
});

describe("journal undo dialog", () => {
  it("brings them back paused when asked", async () => {
    const { user, dialog } = await open(clashing());
    await user.click(await within(dialog).findByRole("radio", { name: "Bring yours back paused" }));
    await user.click(within(dialog).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(commands.fixJournalUndo).toHaveBeenCalledWith(2, "restore_paused"));
  });

  it("without clashes shows the one preview and needs no choice", async () => {
    const { user, dialog } = await open(clashing({ clashes: [], impact_pause: null, impact_keep: impact({ files_changed: ["main.lua"] }) }));
    await waitFor(() => expect(dialog.textContent).toContain("Changes 1 file: main.lua."));
    expect(within(dialog).queryByRole("radio")).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(commands.fixJournalUndo).toHaveBeenCalledWith(2, null));
  });

  it("says when the check is not ready and still lets the user choose", async () => {
    const { user, dialog } = await open(clashing({ impact_keep: null, impact_pause: null }));
    const pause = await within(dialog).findByRole("radio", { name: "Pause the newer fixes and bring yours back" });
    expect(dialog.textContent).toContain("The game code check is not ready yet.");
    await user.click(pause);
    expect((within(dialog).getByRole("button", { name: "Undo" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("shows a refusal inline and stays open", async () => {
    const { user, dialog } = await open(clashing());
    vi.mocked(commands.fixJournalUndo).mockImplementation(() =>
      Promise.resolve({ status: "error" as const, error: { kind: "conflict" as const, message: "1 fix(es) made since change the same patches.", details: null } }),
    );
    await user.click(await within(dialog).findByRole("radio", { name: "Bring yours back paused" }));
    await user.click(within(dialog).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(within(dialog).getByRole("alert").textContent).toContain("1 fix(es) made since change the same patches."));
    expect(screen.getByRole("dialog", { name: TITLE })).toBeTruthy();
    expect(toasts.items).toEqual([]);
  });

  it("an export already undone says so and asks nothing", async () => {
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([], { journal: [] })));
    renderWithTooltips(JournalUndoDialog);
    await fixes.askJournalUndo(step.at);
    expect(toasts.items.some((t) => t.message === "That step is already undone.")).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(commands.fixJournalUndoPreview).not.toHaveBeenCalled();
  });
});
