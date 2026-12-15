import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { PatchDetail, PreviewImpact, PreviewResult } from "../../src/lib/bindings";
import { authorEdges, crossedEdges, moveToRule, type OrderItem } from "../../src/lib/patches/order";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    patchDetail: vi.fn(),
    patchOrderSet: vi.fn(() => ok(null)),
    patchOrderReset: vi.fn(() => ok(null)),
    simulationPreview: vi.fn(),
  },
}));

const impact = (over: Partial<PreviewImpact> = {}): PreviewImpact => ({
  files_changed: ["hud.lua"], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [],
  placement_new: [], breaks_file: false, stack_changes: [], ...over,
});
const previewOf = (over: Partial<PreviewImpact> = {}): PreviewResult => ({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: impact(over) });

import { commands } from "../../src/lib/bindings";
import OrderView from "../../src/screens/mods/patches/OrderView.svelte";
import { renderWithTooltips } from "./harness/render";

const item = (id: string, mod: string, over: Partial<OrderItem> = {}): OrderItem => ({
  id, mod, name: id, priority: 50, before: [], after: [], ...over,
});

describe("order rules from moves", () => {
  const list = [item("a", "m1"), item("b", "m2"), item("c", "m3"), item("d", "m3")];

  it("drag_to_rules_minimal", () => {
    expect(moveToRule(list, 3, 1)).toEqual({ patch: "d", before: ["b"], after: [] });
    expect(moveToRule(list, 0, 2)).toEqual({ patch: "a", before: [], after: ["c"] });
    expect(moveToRule(list, 2, 2)).toBeNull();
  });

  it("crossing_locked_edge_detected", () => {
    // c (by m3) must run after b; d must run before every m1 patch... except d is already after a.
    const locked = [item("a", "m1"), item("b", "m2"), item("c", "m3", { after: ["m2:b"] }), item("d", "m3")];
    expect(authorEdges(locked)).toEqual([{ first: "b", then: "c", setBy: "m3" }]);
    expect(crossedEdges(locked, 2, 0)).toEqual([{ first: "b", then: "c", setBy: "m3" }]);
    expect(crossedEdges(locked, 3, 0)).toEqual([]);
    // Moving b below c also breaks it.
    expect(crossedEdges(locked, 1, 3)).toEqual([{ first: "b", then: "c", setBy: "m3" }]);
  });
});

function detail(id: string, mod: string, index: number, over: Partial<PatchDetail> = {}): PatchDetail {
  return {
    patch_id: id, name: id[0].toUpperCase() + id.slice(1), mod_id: mod, source_file: "", priority: 10 * (index + 1),
    definition: { pattern: { pattern: "x", position: "after", target: "hud.lua", payload: "y", id, name: id, priority: null } },
    positions: [{ target_file: "hud.lua", index, count: 3 }],
    declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [],
    disabled: false, replaces_patch_id: null, ...over,
  };
}

describe("order view", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(previewOf()));
  });

  it("reset_removes_profile_rule and keyboard moves write a rule", async () => {
    const user = userEvent.setup();
    const details: Record<string, PatchDetail> = {
      minimap: detail("minimap", "tactical-hud", 0),
      overlay: detail("overlay", "ai-tweaks", 1, { profile_rules: [{ patch: "overlay", before: ["compass"], after: [] }] }),
      compass: detail("compass", "tactical-hud", 2, { declared_after: ["minimap"] }),
    };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(details[id]));
    renderWithTooltips(OrderView, {
      file: "hud.lua",
      patchIds: ["compass", "minimap", "overlay"],
      modNames: { "tactical-hud": "Tactical HUD", "ai-tweaks": "AI Tweaks" },
      canMutate: true,
      summary: "3 applied",
    });
    const list = await screen.findByRole("list", { name: "Patch order in hud.lua" });
    await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(3));
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map((r) => r.querySelector(".name")?.textContent)).toEqual(["Minimap", "Overlay", "Compass"]);
    expect(rows[1].textContent).toContain("Moved by you");
    expect(rows[2].querySelector("[aria-label^='Must run after']")?.getAttribute("aria-label")).toBe("Must run after Minimap (set by Tactical HUD)");

    await user.click(within(rows[1]).getByRole("button", { name: "Reset" }));
    expect(commands.patchOrderReset).toHaveBeenCalledWith("overlay");

    // Alt+Up on Overlay puts it before Minimap, after a preview.
    rows[1].focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    const dialog = await screen.findByRole("dialog", { name: "Move Overlay?" });
    expect(dialog.textContent).toContain("Overlay will run before Minimap in hud.lua.");
    expect(commands.simulationPreview).toHaveBeenCalledWith({ order_rules: [{ patch: "overlay", before: ["minimap"], after: [] }], focus_file: "hud.lua" });
    expect(commands.patchOrderSet).not.toHaveBeenCalled();
    await waitFor(() => expect(dialog.textContent).toContain("Changes 1 file: hud.lua."));
    await user.click(within(dialog).getByRole("button", { name: "Move it" }));
    await waitFor(() => expect(commands.patchOrderSet).toHaveBeenCalledWith({ patch: "overlay", before: ["minimap"], after: [] }));
  });

  it("a move that would break a file cannot be applied, and stack changes are listed", async () => {
    const user = userEvent.setup();
    const details: Record<string, PatchDetail> = {
      minimap: detail("minimap", "tactical-hud", 0),
      overlay: detail("overlay", "ai-tweaks", 1),
    };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(details[id]));
    const block = (patch_id: string, mod_id: string) => ({ patch_id, patch_name: patch_id, mod_id, first_line: 1, last_line: 1 });
    vi.mocked(commands.simulationPreview).mockImplementation(() =>
      ok(previewOf({
        breaks_file: true, compile_errors_new: ["hud.lua"],
        stack_changes: [{ file: "hud.lua", line: 4, side: "after", anchor_text: "drawRadar()", before: [block("minimap", "tactical-hud"), block("overlay", "ai-tweaks")], after: [block("overlay", "ai-tweaks"), block("minimap", "tactical-hud")] }],
      })),
    );
    renderWithTooltips(OrderView, { file: "hud.lua", patchIds: ["minimap", "overlay"], modNames: { "tactical-hud": "Tactical HUD", "ai-tweaks": "AI Tweaks" }, canMutate: true, summary: "" });
    const list = await screen.findByRole("list", { name: "Patch order in hud.lua" });
    await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(2));
    within(list).getAllByRole("listitem")[1].focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    const dialog = await screen.findByRole("dialog", { name: "Move Overlay?" });
    await waitFor(() => expect(dialog.textContent).toContain("hud.lua would not compile"));
    expect(within(dialog).getByRole("button", { name: "Move it" })).toHaveProperty("disabled", true);
    const changes = within(dialog).getByRole("list", { name: "Shared lines that change" });
    expect(within(changes).getByRole("list", { name: "Now" }).textContent).toBe("Tactical HUDAI Tweaks");
    expect(within(changes).getByRole("list", { name: "After the change" }).textContent).toBe("AI TweaksTactical HUD");
    expect(commands.patchOrderSet).not.toHaveBeenCalled();
  });

  it("a move without relation warnings needs no I understand", async () => {
    const user = userEvent.setup();
    const details: Record<string, PatchDetail> = {
      minimap: detail("minimap", "tactical-hud", 0),
      overlay: detail("overlay", "ai-tweaks", 1),
    };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(details[id]));
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(previewOf({ relation_warnings: [] })));
    renderWithTooltips(OrderView, { file: "hud.lua", patchIds: ["minimap", "overlay"], modNames: {}, canMutate: true, summary: "" });
    const list = await screen.findByRole("list", { name: "Patch order in hud.lua" });
    await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(2));
    within(list).getAllByRole("listitem")[1].focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    const dialog = await screen.findByRole("dialog", { name: "Move Overlay?" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Move it" })).toHaveProperty("disabled", false));
    expect(within(dialog).queryByRole("checkbox", { name: "I understand" })).toBeNull();
  });

  it("moving across an author rule asks first", async () => {
    const user = userEvent.setup();
    const details: Record<string, PatchDetail> = {
      minimap: detail("minimap", "tactical-hud", 0),
      compass: detail("compass", "tactical-hud", 1, { declared_after: ["minimap"] }),
    };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(details[id]));
    renderWithTooltips(OrderView, { file: "hud.lua", patchIds: ["minimap", "compass"], modNames: { "tactical-hud": "Tactical HUD" }, canMutate: true, summary: "" });
    const list = await screen.findByRole("list", { name: "Patch order in hud.lua" });
    await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(2));
    within(list).getAllByRole("listitem")[1].focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    const dialog = await screen.findByRole("dialog", { name: "Override Tactical HUD's rule for this profile?" });
    expect(dialog.textContent).toContain("Compass must run after Minimap");
    expect(commands.patchOrderSet).not.toHaveBeenCalled();
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Override for this profile" })).toHaveProperty("disabled", false));
    await user.click(within(dialog).getByRole("button", { name: "Override for this profile" }));
    await waitFor(() => expect(commands.patchOrderSet).toHaveBeenCalledWith({ patch: "compass", before: ["minimap"], after: [] }));
  });
});

void render;
