import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { CompatExportPreview, CompatExportRequest, FixView } from "../../src/lib/bindings";
import { fix, view } from "./fix-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    fixesList: vi.fn(),
    compatExportPreview: vi.fn(),
    compatExport: vi.fn(),
    fixJournalUndo: vi.fn(() => ok(null)),
    fixJournalUndoPreview: vi.fn(() =>
      ok({
        op: "compat_export", label: "", restores: ["Keep Halt reset next to GCore's copy of its line"], turns_off_mods: ["Compatibility patch"], clashes: [],
        impact_keep: {
          files_changed: [], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: false, stack_changes: [],
        },
        impact_pause: null,
      }),
    ),
    fixUndoPreview: vi.fn(() => new Promise(() => {})),
  },
}));

import { commands } from "../../src/lib/bindings";
import { equivalenceBadge, requirementText } from "../../src/lib/patches/compat";
import { fixes } from "../../src/lib/stores/fixes.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import FixesView from "../../src/screens/mods/patches/FixesView.svelte";
import JournalUndoDialog from "../../src/screens/mods/patches/JournalUndoDialog.svelte";
import { renderWithTooltips } from "./harness/render";

const anchor = fix({
  id: "fx_9", label: "Keep Halt reset next to GCore's copy of its line", kind: "anchor", target_file: "scripts/orders.lua",
  patch: { patch_id: "ai-halt", mod_id: "ai-tweaks", name: "Halt reset", mod_name: "AI Tweaks" },
});

function preview(over: Partial<CompatExportPreview> = {}): CompatExportPreview {
  return {
    mod_id: "compat_ai_tweaks_gcore", name: "Compatibility patch for AI Tweaks and GCore", version: "1.0.0",
    requires: [
      { mod_id: "ai-tweaks", name: "AI Tweaks", version: "0.9.2", range: ">=0.9.2", reasons: ["it changes AI Tweaks's patch"] },
      { mod_id: "gcore", name: "GCore", version: "1.4.0", range: ">=1.4.0", reasons: ["it places code next to GCore's change"] },
    ],
    load_after: ["ai-tweaks", "gcore"],
    files: [
      { name: "mod.json", text: '{\n  "id": "compat_ai_tweaks_gcore"\n}' },
      { name: "qm.toml", text: '[[overrides]]\npatch = "ai-tweaks:ai-halt"\n' },
      { name: "README.txt", text: "Compatibility patch for AI Tweaks and GCore\n" },
    ],
    equivalence: { kind: "equivalent" }, included: ["fx_9"], refused: [], ...over,
  };
}

function setPreview(p: CompatExportPreview | ((req: CompatExportRequest) => CompatExportPreview)) {
  vi.mocked(commands.compatExportPreview).mockImplementation((req: CompatExportRequest) => ok(typeof p === "function" ? p(req) : p));
}

async function openDialog(list: FixView[] = [anchor]) {
  const user = userEvent.setup();
  vi.mocked(commands.fixesList).mockImplementation(() => ok(view(list)));
  await fixes.load();
  renderWithTooltips(FixesView, { modNames: {}, canMutate: true });
  // Mounted once in App: the toast's Undo asks there.
  renderWithTooltips(JournalUndoDialog);
  await user.click(within(screen.getByRole("article", { name: list[0].label })).getByRole("button", { name: "Save as compatibility patch..." }));
  const dialog = await screen.findByRole("dialog", { name: "Save as compatibility patch" });
  return { user, dialog };
}

beforeEach(() => {
  vi.clearAllMocks();
  fixes.reset();
  toasts.items = [];
  profiles.active = { id: "p1", name: "Main", created_at: "", updated_at: "", enabled_mods: [], separators: [], mod_priorities: {}, notices_seen: ["fixes_import_v1"] };
  setPreview(preview());
});

afterEach(() => vi.restoreAllMocks());

describe("export dialog", () => {
  it("shows the id, what it requires and why, the fixes and the files, and saves", async () => {
    const { user, dialog } = await openDialog();
    await waitFor(() => expect(within(dialog).getByText("Same game code as now")).toBeTruthy());
    expect(commands.compatExportPreview).toHaveBeenCalledWith({ fix_ids: ["fx_9"], name: "" });
    // The id is shown, not edited; the name starts as the backend's.
    expect(within(dialog).getByRole("list", { name: "Compatibility patch" }).textContent).toContain("compat_ai_tweaks_gcore");
    expect(within(dialog).queryByRole("textbox", { name: "Id" })).toBeNull();
    expect((within(dialog).getByRole("textbox", { name: "Name" }) as HTMLInputElement).value).toBe("Compatibility patch for AI Tweaks and GCore");
    const req = within(dialog).getByRole("list", { name: "Requires" });
    expect(req.textContent).toContain("GCore 1.4.0 or newer (it places code next to GCore's change)");
    expect(within(dialog).getByRole("list", { name: "Fixes it includes" }).textContent).toContain(anchor.label);
    expect(within(dialog).getByLabelText("qm.toml").textContent).toContain('patch = "ai-tweaks:ai-halt"');

    vi.mocked(commands.compatExport).mockImplementation(() =>
      ok({ mod_id: "compat_ai_tweaks_gcore", version: "1.0.0", shown_path: "C:\\QM\\library\\compat_ai_tweaks_gcore\\1.0.0", removed_fix_ids: ["fx_9"] }),
    );
    vi.mocked(commands.fixesList).mockImplementation(() =>
      ok(view([], { journal: [{ index: 3, at: "", op: "compat_export", label: 'Saved as compatibility patch "x"', removed: 1, added: 0 }] })),
    );
    await user.click(within(dialog).getByRole("button", { name: "Save compatibility patch" }));
    await waitFor(() => expect(commands.compatExport).toHaveBeenCalledWith({ fix_ids: ["fx_9"], name: "Compatibility patch for AI Tweaks and GCore" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Save as compatibility patch" })).toBeNull());
    const toast = await waitFor(() => {
      const t = toasts.items.find((x) => x.message === "Saved to your mod library. It replaces this fix in this profile.");
      expect(t).toBeTruthy();
      return t!;
    });
    // Undo asks first, then reverts the whole step through the journal.
    toast.actions?.find((a) => a.label === "Undo")?.run();
    const ask = await screen.findByRole("dialog", { name: 'Undo "Saved as compatibility patch x"?' });
    await waitFor(() => expect(within(ask).getByText("The game code does not change.")).toBeTruthy());
    expect(commands.fixJournalUndoPreview).toHaveBeenCalledWith(3);
    expect(within(ask).getByRole("list", { name: "Brought back" }).textContent).toContain(anchor.label);
    expect(commands.fixJournalUndo).not.toHaveBeenCalled();
    await user.click(within(ask).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(commands.fixJournalUndo).toHaveBeenCalledWith(3, null));
    await waitFor(() => expect(toasts.items.some((x) => x.message === "Your fixes are back. The compatibility patch is turned off.")).toBe(true));
  });

  it("keeps Save on while a new name is checked", async () => {
    const { user, dialog } = await openDialog();
    const name = await within(dialog).findByRole("textbox", { name: "Name" });
    await waitFor(() => expect((name as HTMLInputElement).value).toBe("Compatibility patch for AI Tweaks and GCore"));
    // The re-check does not answer: the last answer stays and Save still works.
    vi.mocked(commands.compatExportPreview).mockImplementation(() => new Promise(() => {}));
    vi.mocked(commands.compatExport).mockImplementation(() =>
      ok({ mod_id: "compat_ai_tweaks_gcore", version: "1.0.0", shown_path: "", removed_fix_ids: ["fx_9"] }),
    );
    await user.clear(name);
    await user.type(name, "Halt fix");
    const save = within(dialog).getByRole("button", { name: "Save compatibility patch" }) as HTMLButtonElement;
    await user.click(save);
    expect(commands.compatExportPreview).toHaveBeenLastCalledWith({ fix_ids: ["fx_9"], name: "Halt fix" });
    await waitFor(() => expect(commands.compatExport).toHaveBeenCalledWith({ fix_ids: ["fx_9"], name: "Halt fix" }));
  });

  it("shows that a new name is being checked", async () => {
    const { user, dialog } = await openDialog();
    const name = await within(dialog).findByRole("textbox", { name: "Name" });
    await waitFor(() => expect((name as HTMLInputElement).value).toBe("Compatibility patch for AI Tweaks and GCore"));
    vi.mocked(commands.compatExportPreview).mockImplementation(() => new Promise(() => {}));
    await user.clear(name);
    await user.type(name, "Halt fix");
    await user.tab();
    await waitFor(() => expect(within(dialog).getByText("Checking the new name...")).toBeTruthy());
    expect(within(dialog).getByText("Same game code as now")).toBeTruthy();
    expect((within(dialog).getByRole("button", { name: "Save compatibility patch" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("each export's Undo undoes that export, wherever it is in the journal now", async () => {
    const entry = (index: number, at: string) => ({ index, at, op: "compat_export", label: `Saved as compatibility patch "${at}"`, removed: 1, added: 0 });
    const { user, dialog } = await openDialog();
    await waitFor(() => expect(within(dialog).getByText("Same game code as now")).toBeTruthy());
    vi.mocked(commands.compatExport).mockImplementation(() =>
      ok({ mod_id: "compat_ai_tweaks_gcore", version: "1.0.0", shown_path: "", removed_fix_ids: ["fx_9"] }),
    );
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([], { journal: [entry(0, "A"), entry(1, "B")] })));
    await user.click(within(dialog).getByRole("button", { name: "Save compatibility patch" }));
    const toast = await waitFor(() => {
      const t = toasts.items.find((x) => x.message.startsWith("Saved to your mod library."));
      expect(t).toBeTruthy();
      return t!;
    });
    // Export A was undone since, so B moved to position 0.
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([], { journal: [entry(0, "B")] })));
    toast.actions?.find((a) => a.label === "Undo")?.run();
    const ask = await screen.findByRole("dialog", { name: 'Undo "Saved as compatibility patch B"?' });
    await waitFor(() => expect(commands.fixJournalUndoPreview).toHaveBeenCalledWith(0));
    await user.click(await within(ask).findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(commands.fixJournalUndo).toHaveBeenCalledWith(0, null));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: 'Undo "Saved as compatibility patch B"?' })).toBeNull());

    // Once B is undone too, its Undo does nothing.
    vi.mocked(commands.fixJournalUndo).mockClear();
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([], { journal: [] })));
    toast.actions?.find((a) => a.label === "Undo")?.run();
    await waitFor(() => expect(toasts.items.some((x) => x.message === "That step is already undone.")).toBe(true));
    expect(commands.fixJournalUndo).not.toHaveBeenCalled();
  });

  it("lists the fixes it cannot include and keeps Save off", async () => {
    const reason = "An adjusted copy cannot be saved as a compatibility patch.";
    setPreview(preview({ refused: [{ fix_id: "fx_9", reason }], included: [], requires: [], files: [], mod_id: "", equivalence: { kind: "not_checked", reason: "None of these fixes can be saved as a compatibility patch." } }));
    const { dialog } = await openDialog();
    const refused = await within(dialog).findByRole("list", { name: "Fixes it cannot include" });
    expect(refused.textContent).toContain(`${anchor.label}: ${reason}`);
    expect(dialog.textContent).toContain("None of these fixes can be saved as a compatibility patch.");
    expect((within(dialog).getByRole("button", { name: "Save compatibility patch" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("is offered only for kinds that can be saved, and off while blocked", async () => {
    vi.mocked(commands.fixesList).mockImplementation(() =>
      ok(view([
        fix({ id: "fx_c", label: "Adjusted copy of Hotkeys", kind: "adjusted_copy", can_export: false, export_blocked_reason: "An adjusted copy cannot be saved as a compatibility patch." }),
        fix({ id: "fx_p", label: "Paused fix", paused: true, status: { state: "paused" }, status_text: "Paused", can_export: false, export_blocked_reason: "It is paused. Resume it first." }),
        fix({ id: "fx_s", label: "Put GDumper's block below Tactical Overhaul's", kind: "stack_rule" }),
        fix({ id: "fx_e", label: "Run Halt as separate edits", kind: "apply_as" }),
        fix({ id: "fx_h", label: "Keep GCore's change to a line", kind: "skip_hunk" }),
      ])),
    );
    await fixes.load();
    renderWithTooltips(FixesView, { modNames: {}, canMutate: true });
    expect(within(screen.getByRole("article", { name: "Adjusted copy of Hotkeys" })).queryByRole("button", { name: "Save as compatibility patch..." })).toBeNull();
    for (const name of ["Put GDumper's block below Tactical Overhaul's", "Run Halt as separate edits", "Keep GCore's change to a line"]) {
      expect(within(screen.getByRole("article", { name })).getByRole("button", { name: "Save as compatibility patch..." })).toHaveProperty("disabled", false);
    }
    const paused = within(screen.getByRole("article", { name: "Paused fix" })).getByRole("button", { name: "Save as compatibility patch..." }) as HTMLButtonElement;
    expect(paused.disabled).toBe(true);
    expect(paused.title).toBe("It is paused. Resume it first.");
  });

  it("words the requirements and the verdict", () => {
    expect(requirementText({ mod_id: "x", name: "X", version: null, range: "*", reasons: [] })).toBe("X");
    expect(requirementText({ mod_id: "x", name: "X", version: "2.0", range: ">=2.0", reasons: ["a", "b"] })).toBe("X 2.0 or newer (a; b)");
    expect(equivalenceBadge({ kind: "differs", files: [] }).tone).toBe("danger");
  });
});
