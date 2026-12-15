// Root-cause grouping and inferred edges.
import { describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { DetectedConflict, FailureGroup, InferredEdge, PatchDetail } from "../../src/lib/bindings";
import { edgeLanes, edgeText, foldConflicts, groupText, laneSegments } from "../../src/lib/patches/groups";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    patchDetail: vi.fn(),
    patchOrderSet: vi.fn(() => ok(null)),
    patchOrderReset: vi.fn(() => ok(null)),
    simulationPreview: vi.fn(),
  },
}));

import { commands } from "../../src/lib/bindings";
import FailureGroupRow from "../../src/screens/mods/patches/FailureGroupRow.svelte";
import OrderView from "../../src/screens/mods/patches/OrderView.svelte";
import { renderWithTooltips } from "./harness/render";

const modName = (id: string) => ({ gcore: "GCore", "ai-tweaks": "AI Tweaks", "tactical-hud": "Tactical HUD" })[id] ?? id;

function conflict(id: string, patch: string, kind = "broken_anchor_replaced", file = "main.lua"): DetectedConflict {
  return {
    id, severity: "error", kind, target_file: file, mod_a_id: "m", mod_b_id: null, patch_a_id: patch, patch_b_id: null,
    description: `${patch} broke.`, suggestions: [],
  };
}

const group: FailureGroup = {
  target_file: "main.lua", root: "core-halt", root_mod: "gcore", root_name: "Clear pathfinding on Halt", reason: "no_match",
  members: [
    { patch_id: "a", mod_id: "ai-tweaks", name: "Halt reset" },
    { patch_id: "b", mod_id: "ai-tweaks", name: "Halt aim" },
    { patch_id: "c", mod_id: "tactical-hud", name: "Halt marker" },
  ],
};

describe("group text", () => {
  it("names the root, its mod and why", () => {
    expect(groupText(group, modName)).toBe("3 patches fail because GCore's Clear pathfinding on Halt no longer applies.");
    expect(groupText({ ...group, members: group.members.slice(0, 1), reason: "turned_off" }, modName)).toBe(
      "1 patch fails because GCore's Clear pathfinding on Halt is turned off.",
    );
    expect(groupText({ ...group, reason: "skipped" }, modName)).toContain("is skipped.");
  });
});

describe("folding conflicts", () => {
  it("folds the root's and members' failures into one row where the first one was", () => {
    const list = [
      conflict("other", "x"),
      conflict("b", "b"),
      conflict("root", "core-halt"),
      conflict("note", "a", "sites_lost"),
      conflict("a", "a"),
      conflict("elsewhere", "a", "broken_anchor_replaced", "scripts/ai.lua"),
    ];
    const rows = foldConflicts(list, [group]);
    expect(rows.map((r) => (r.kind === "one" ? r.conflict.id : "group"))).toEqual(["other", "group", "note", "elsewhere"]);
    const g = rows[1];
    if (g.kind !== "group") throw new Error("no group row");
    expect(g.root.map((c) => c.id)).toEqual(["root"]);
    expect(g.members.map((m) => [m.member.patch_id, m.conflicts.map((c) => c.id)])).toEqual([["a", ["a"]], ["b", ["b"]], ["c", []]]);
  });

  it("adds no row for a group with nothing in the list", () => {
    const rows = foldConflicts([conflict("other", "x")], [group]);
    expect(rows).toEqual([{ kind: "one", conflict: conflict("other", "x") }]);
  });

  it("shows one row with the members folded", async () => {
    const user = userEvent.setup();
    const [row] = foldConflicts([conflict("root", "core-halt"), conflict("a", "a"), conflict("b", "b")], [group]);
    if (row.kind !== "group") throw new Error("no group row");
    const onresolve = vi.fn();
    renderWithTooltips(FailureGroupRow, { row, modName, onresolve });
    expect(screen.getByText("3 patches fail because GCore's Clear pathfinding on Halt no longer applies.")).toBeTruthy();
    const details = screen.getByText("Show the 3 patches").closest("details")!;
    expect(details.open).toBe(false);
    const members = within(details).getByRole("list", { name: "Patches that fail with it" });
    expect(within(members).getAllByRole("listitem").map((li) => li.querySelector(".name")?.textContent)).toEqual(["Halt reset", "Halt aim", "Halt marker"]);
    // The root's Resolve is outside the fold.
    const buttons = screen.getAllByRole("button", { name: "Resolve..." });
    await user.click(buttons[0]);
    expect(onresolve).toHaveBeenCalledWith("root");
  });
});

const edge = (patch: string, uses: string): InferredEdge => ({ target_file: "hud.lua", patch_id: patch, mod_id: "m", uses_patch_id: uses, uses_mod_id: "n" });

describe("inferred edges", () => {
  it("puts overlapping edges in their own lanes", () => {
    const ids = ["a", "b", "c", "d"];
    const lanes = edgeLanes(ids, [edge("c", "a"), edge("d", "b"), edge("b", "a"), edge("c", "a"), edge("x", "a")], (id) => id.toUpperCase());
    expect(lanes).toEqual([
      { user: 1, source: 0, lane: 0, text: "Inferred: B uses A's line" },
      { user: 2, source: 0, lane: 1, text: "Inferred: C uses A's line" },
      { user: 3, source: 1, lane: 2, text: "Inferred: D uses B's line" },
    ]);
    expect([0, 1, 2, 3].map((r) => laneSegments(lanes, r))).toEqual([
      ["top", "top", "none"],
      ["bottom", "through", "top"],
      ["none", "bottom", "through"],
      ["none", "none", "bottom"],
    ]);
  });

  it("reuses a lane once an edge has ended", () => {
    const lanes = edgeLanes(["a", "b", "c", "d"], [edge("b", "a"), edge("d", "c")], (id) => id);
    expect(lanes.map((l) => l.lane)).toEqual([0, 0]);
    expect(edgeText("Compass", "Minimap")).toBe("Inferred: Compass uses Minimap's line");
  });

  it("the Order view draws them with a tooltip on each end", async () => {
    const detail = (id: string, index: number): PatchDetail => ({
      patch_id: id, name: id[0].toUpperCase() + id.slice(1), mod_id: "tactical-hud", source_file: "", priority: 10,
      definition: { pattern: { pattern: "x", position: "after", target: "hud.lua", payload: "y", id, name: id, priority: null } },
      positions: [{ target_file: "hud.lua", index, count: 3 }],
      declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [], disabled: false, replaces_patch_id: null,
    });
    const details: Record<string, PatchDetail> = { minimap: detail("minimap", 0), overlay: detail("overlay", 1), compass: detail("compass", 2) };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(details[id]));
    renderWithTooltips(OrderView, {
      file: "hud.lua", patchIds: ["minimap", "overlay", "compass"], modNames: {}, canMutate: true, summary: "",
      edges: [edge("compass", "minimap")],
    });
    const list = await screen.findByRole("list", { name: "Patch order in hud.lua" });
    await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(3));
    const rows = within(list).getAllByRole("listitem");
    expect(within(rows[0]).getByRole("img", { name: "Inferred: Compass uses Minimap's line" })).toBeTruthy();
    expect(within(rows[2]).getByRole("img", { name: "Inferred: Compass uses Minimap's line" })).toBeTruthy();
    expect(rows.map((r) => [...r.querySelectorAll(".lane")].map((l) => l.classList[1]))).toEqual([["top"], ["through"], ["bottom"]]);
  });

  it("the Order view draws no lanes without edges", async () => {
    vi.mocked(commands.patchDetail).mockImplementation((id: string) =>
      ok({
        patch_id: id, name: id, mod_id: "m", source_file: "", priority: 10,
        definition: { pattern: { pattern: "x", position: "after", target: "hud.lua", payload: "y", id, name: id, priority: null } },
        positions: [{ target_file: "hud.lua", index: 0, count: 1 }],
        declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [], disabled: false, replaces_patch_id: null,
      }),
    );
    renderWithTooltips(OrderView, { file: "hud.lua", patchIds: ["solo"], modNames: {}, canMutate: true, summary: "" });
    const list = await screen.findByRole("list", { name: "Patch order in hud.lua" });
    await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(1));
    expect(list.querySelector(".lanes")).toBeNull();
  });
});
