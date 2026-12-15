import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LoadOrderUpdate, ModProfile, QmError } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: QmError["kind"]) =>
  Promise.resolve({ status: "error" as const, error: { kind, message: `failed: ${kind}`, details: null } });
const resolution = { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" };

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    loadOrderSet: vi.fn(() => ok(resolution)),
    modSetEnabled: vi.fn((id: string, enabled: boolean) => ok({ id, enabled })),
    loadOrderGet: vi.fn(() => ok({ status: "ready", data: resolution })),
  },
}));

import { commands } from "../../src/lib/bindings";
import type { OrderRow } from "../../src/lib/modlist/order";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import { ModListController } from "../../src/screens/mods/modlist-controller.svelte";

const loadOrderSet = vi.mocked(commands.loadOrderSet);
const modSetEnabled = vi.mocked(commands.modSetEnabled);

const mods = [
  mod("a", { load_priority: 10 }),
  mod("b", { load_priority: 20 }),
  mod("c", { load_priority: 30, enabled: false }),
];

function profile(overrides: Partial<ModProfile> = {}): ModProfile {
  return {
    id: "p1",
    name: "P1",
    created_at: "",
    updated_at: "",
    enabled_mods: ["a", "b"],
    mod_priorities: { a: 10, b: 20, c: 30 },
    separators: [{ id: "s1", title: "Core", color: "sep-1", insert_before_mod_id: "a" }],
    locked_mods: [],
    ...overrides,
  };
}

const keys = (rows: OrderRow[]) => rows.map((r) => (r.kind === "mod" ? r.id : `sep:${r.sep.id}`));
const lastUpdate = (): LoadOrderUpdate => loadOrderSet.mock.calls.at(-1)![0];

let c: ModListController;

beforeEach(() => {
  vi.clearAllMocks();
  app.startupDone = true;
  game.banner = null;
  c = new ModListController();
  c.load(mods, profile());
});

afterEach(() => {
  loadOrderSet.mockReset();
  loadOrderSet.mockImplementation(() => ok(resolution));
  modSetEnabled.mockReset();
  modSetEnabled.mockImplementation((id: string, enabled: boolean) => ok({ id, enabled }) as never);
});

describe("ModListController", () => {
  it("move_persists_priorities", async () => {
    await c.move(["a"], 3);
    expect(keys(c.rows)).toEqual(["sep:s1", "b", "c", "a"]);
    expect(loadOrderSet).toHaveBeenCalledTimes(1);
    const update = lastUpdate();
    expect(update.mod_priorities).toEqual({ b: 10, c: 20, a: 30 });
    expect(update.separators).toEqual([{ id: "s1", title: "Core", color: "sep-1", insert_before_mod_id: "b" }]);
    expect(c.canUndo).toBe(true);
  });

  it("failed_save_reverts_and_skips_undo", async () => {
    loadOrderSet.mockImplementation(() => err("game_running"));
    const before = JSON.stringify(c.rows);
    const pending = c.move(["a"], 3);
    expect(keys(c.rows)).toEqual(["sep:s1", "b", "c", "a"]); // optimistic
    await pending;
    expect(JSON.stringify(c.rows)).toBe(before);
    expect(c.canUndo).toBe(false);
    expect(game.banner).toBe("failed: game_running");
  });

  it("undo_redo_replays_commands", async () => {
    await c.move(["a"], 3);
    await c.undo();
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
    expect(lastUpdate().mod_priorities).toEqual({ a: 10, b: 20, c: 30 });
    expect(c.canUndo).toBe(false);
    expect(c.canRedo).toBe(true);
    await c.redo();
    expect(keys(c.rows)).toEqual(["sep:s1", "b", "c", "a"]);
    expect(lastUpdate().mod_priorities).toEqual({ b: 10, c: 20, a: 30 });
    expect(loadOrderSet).toHaveBeenCalledTimes(3);

    await c.setEnabled(["b"], false);
    await c.undo();
    expect(modSetEnabled.mock.calls).toEqual([
      ["b", false],
      ["b", true],
    ]);
    expect(c.enabled.b).toBe(true);
  });

  it("set_enabled_multi_calls_each", async () => {
    await c.setEnabled(["a", "b", "c"], false);
    expect(modSetEnabled.mock.calls).toEqual([
      ["a", false],
      ["b", false],
    ]);
    expect(c.enabled).toEqual({ a: false, b: false, c: false });
    expect(loadOrderSet).not.toHaveBeenCalled();
    expect(c.canUndo).toBe(true);
  });

  it("keeps the resolution not ready from an enable write until the reload after it lands", async () => {
    loadOrder.resolution = { status: "ready", data: resolution };
    let finish!: (v: unknown) => void;
    modSetEnabled.mockImplementationOnce(() => new Promise((r) => (finish = r)) as never);
    let resolveReload!: (v: unknown) => void;
    vi.mocked(commands.loadOrderGet).mockImplementationOnce(() => new Promise((r) => (resolveReload = r)) as never);
    const write = c.setEnabled(["b"], false);
    await vi.waitFor(() => expect(modSetEnabled).toHaveBeenCalledWith("b", false));
    expect(loadOrder.resolutionReady).toBe(false);
    finish({ status: "ok", data: { ...mods[1], enabled: false } });
    await write;
    expect(commands.loadOrderGet).toHaveBeenCalledTimes(1);
    expect(loadOrder.resolutionReady).toBe(false);
    resolveReload({ status: "ok", data: { status: "ready", data: resolution } });
    await vi.waitFor(() => expect(loadOrder.resolutionReady).toBe(true));
  });

  it("an orphan separator survives a save as the last row, pointing at nothing", async () => {
    c = new ModListController();
    c.load(mods, profile({ separators: [{ id: "s1", title: "Core", color: "sep-1", insert_before_mod_id: "a" }, { id: "old", title: "Old", color: "sep-2", insert_before_mod_id: "uninstalled" }] }));
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c", "sep:old"]);
    await c.move(["a"], 2);
    expect(keys(c.rows)).toEqual(["sep:s1", "b", "a", "c", "sep:old"]);
    expect(lastUpdate().separators.map((x) => [x.id, x.insert_before_mod_id])).toEqual([
      ["s1", "b"],
      ["old", null],
    ]);
    // The saved document reloads into the same rows.
    const saved = profile({ ...lastUpdate() });
    const reloaded = new ModListController();
    reloaded.load(mods, saved);
    expect(keys(reloaded.rows)).toEqual(keys(c.rows));
  });

  it("a failed undo keeps both stacks as they were", async () => {
    await c.move(["a"], 3);
    loadOrderSet.mockImplementation(() => err("io"));
    await c.undo();
    expect(keys(c.rows)).toEqual(["sep:s1", "b", "c", "a"]);
    expect(c.canUndo).toBe(true);
    expect(c.canRedo).toBe(false);
  });

  it("does nothing before startup is done", async () => {
    app.startupDone = false;
    await c.move(["a"], 3);
    await c.setEnabled(["a"], false);
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
    expect(loadOrderSet).not.toHaveBeenCalled();
    expect(modSetEnabled).not.toHaveBeenCalled();
  });

  it("adds, updates and removes separators through load_order_set", async () => {
    await c.addSeparator("Tweaks", "sep-3", "c");
    const added = lastUpdate().separators.find((s) => s.title === "Tweaks")!;
    expect(added).toMatchObject({ color: "sep-3", insert_before_mod_id: "c" });
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", `sep:${added.id}`, "c"]);

    await c.updateSeparator(added.id, { title: "Fixes", color: "sep-5" });
    expect(lastUpdate().separators.find((s) => s.id === added.id)).toMatchObject({ title: "Fixes", color: "sep-5" });

    await c.removeSeparator(added.id);
    expect(lastUpdate().separators.map((s) => s.id)).toEqual(["s1"]);
    expect(loadOrderSet).toHaveBeenCalledTimes(3);
  });

  it("toggleLock persists locked_mods and locked rows hold their index", async () => {
    await c.toggleLock("b");
    expect(lastUpdate().locked_mods).toEqual(["b"]);
    expect(c.locked.has("b")).toBe(true);
    await c.move(["a"], 3);
    expect(keys(c.rows)).toEqual(["sep:s1", "c", "b", "a"]);
  });

  it("an unchanged move sends nothing", async () => {
    await c.move(["a"], 0);
    await c.move(["a"], 0);
    expect(loadOrderSet).toHaveBeenCalledTimes(1);
    expect(keys(c.rows)).toEqual(["a", "sep:s1", "b", "c"]);
  });

  it("a non-command error rolls back and shows its own toast", async () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => {});
    loadOrderSet.mockImplementation(() => {
      throw new TypeError("boom");
    });
    await c.move(["a"], 3);
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
    expect(c.canUndo).toBe(false);
    expect(toasts.items.at(-1)).toMatchObject({
      tone: "error",
      message: "Couldn't save the mod list. Your change was undone.",
      details: "TypeError: boom",
    });
    expect(spy).toHaveBeenCalled();
    spy.mockRestore();
  });

  it("a partial multi-enable failure keeps the saved part and makes it undoable", async () => {
    modSetEnabled.mockImplementationOnce((id: string, enabled: boolean) => ok({ id, enabled }) as never);
    modSetEnabled.mockImplementationOnce(() => err("io") as never);
    await c.setEnabled(["a", "b"], false);
    expect(c.enabled).toMatchObject({ a: false, b: true });
    expect(c.canUndo).toBe(true);
    await c.undo();
    expect(modSetEnabled.mock.calls.at(-1)).toEqual(["a", true]);
    expect(c.enabled).toMatchObject({ a: true, b: true });
  });

  it("a failed save drops the change queued on top of it", async () => {
    loadOrderSet.mockImplementationOnce(() => err("io") as never);
    const first = c.move(["a"], 3);
    const second = c.move(["b"], 3);
    expect(keys(c.rows)).toEqual(["sep:s1", "c", "a", "b"]); // both optimistic
    await Promise.all([first, second]);
    expect(loadOrderSet).toHaveBeenCalledTimes(1);
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
    expect(c.canUndo).toBe(false);
  });

  it("a failed second save keeps the first one", async () => {
    loadOrderSet.mockImplementationOnce(() => ok(resolution) as never);
    loadOrderSet.mockImplementationOnce(() => err("io") as never);
    const first = c.move(["a"], 3);
    const second = c.move(["b"], 3);
    await Promise.all([first, second]);
    expect(loadOrderSet).toHaveBeenCalledTimes(2);
    expect(keys(c.rows)).toEqual(["sep:s1", "b", "c", "a"]);
    expect(c.canUndo).toBe(true);
    await c.undo();
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
  });

  it("undo pressed during a save waits for it instead of being dropped", async () => {
    const move = c.move(["a"], 3);
    expect(c.busy).toBe(true);
    const undo = c.undo();
    await Promise.all([move, undo]);
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
    expect(loadOrderSet).toHaveBeenCalledTimes(2);
    expect(c.canUndo).toBe(false);
    expect(c.canRedo).toBe(true);
  });

  it("collapse persists but is not an undo step, and undo keeps the collapsed state", async () => {
    await c.move(["a"], 3);
    await c.updateSeparator("s1", { collapsed: true });
    expect(lastUpdate().separators[0]).toMatchObject({ id: "s1", collapsed: true });
    await c.undo(); // undoes the move, not the collapse
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
    const sep = c.rows[0];
    expect(sep.kind === "separator" && sep.sep.collapsed).toBe(true);
    expect(c.canUndo).toBe(false);
  });

  it("sync keeps undo history for the same profile and clears it on a profile switch", async () => {
    await c.move(["a"], 3);
    c.sync(mods, profile({ mod_priorities: { b: 10, c: 20, a: 30 } }));
    expect(c.canUndo).toBe(true);
    c.sync(mods, profile({ id: "p2" }));
    expect(c.canUndo).toBe(false);
    expect(keys(c.rows)).toEqual(["sep:s1", "a", "b", "c"]);
  });
});
