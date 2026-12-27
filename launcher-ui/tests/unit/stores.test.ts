import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const resolution = (tag: string) => ({ ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: tag });
const simulation = (total: number) => ({ total_patches: total, applied_patches: total, broken_anchors: 0, conflicts: [], files: [] });
const report = (checked_at: string) => ({ checked_at, rate_limit_mode: "x", launcher: {}, mods: [] });
const patch = (patch_id: string) => ({ patch_id, name: null, target_file: "a.lua", state: "applied", conflicts: [] });
const summary = (id: string, is_active: boolean) => ({ id, name: id, description: "", enabled_count: 0, is_active, linked_save_profile_id: "default", updated_at: "", is_builtin: false });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    modsList: vi.fn(() => ok({ status: "ready", data: [] })),
    profilesList: vi.fn(() => ok([])),
    gameStatus: vi.fn(() =>
      ok({ stage: { stage: "idle" }, profile_id: null, is_modded: false }),
    ),
    jobsList: vi.fn(() => ok([])),
    appInfo: vi.fn(() => ok({ version: "1.0.0", data_dir: "", is_portable: false, game: { status: "loading" } })),
    settingsGet: vi.fn(() => ok(null)),
    startupStatus: vi.fn(() => ok({ done: true, recovered: null, attached_pid: null })),
    loadOrderGet: vi.fn(() => ok({ status: "ready", data: resolution("base") })),
    simulationGet: vi.fn(() => ok({ status: "ready", data: simulation(1) })),
    updatesGet: vi.fn(() => ok({ status: "ready", data: report("2026-01-01") })),
    modPatchesGet: vi.fn((id: string) => ok({ status: "ready", data: [patch(id)] })),
    modsPatchesGet: vi.fn((ids: string[]) => ok({ status: "ready", data: Object.fromEntries(ids.map((id) => [id, [patch(id)]])) })),
    profileGet: vi.fn((id: string) => ok({ id, name: id, enabled_mods: [] })),
    gameLaunch: vi.fn(() => ok({ stage: { stage: "deploying" }, profile_id: "p", is_modded: true })),
  },
}));

import { commands } from "../../src/lib/bindings";
import { emitMock } from "../../src/lib/events";
import { connectStores } from "../../src/lib/stores";
import { app } from "../../src/lib/stores/app.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { patches } from "../../src/lib/stores/patches.svelte";
import { prelaunch } from "../../src/lib/stores/prelaunch.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { selection } from "../../src/lib/stores/selection.svelte";

/** Marks the active profile as the built-in Vanilla profile (or not). */
function setVanillaActive(on: boolean): void {
  profiles.list = profiles.list.map((p) => (p.is_active ? { ...p, is_builtin: on } : p));
}

let disconnect: () => void = () => {};

beforeEach(() => {
  vi.stubEnv("VITE_MOCK", "1");
  disconnect = connectStores();
  vi.clearAllMocks();
  patches.reset();
});

afterEach(() => {
  disconnect();
  vi.unstubAllEnvs();
});

describe("stores", () => {
  it("reload only the invalidated scope", async () => {
    emitMock({ type: "invalidated", scope: "mods" });
    await vi.waitFor(() => expect(commands.modsList).toHaveBeenCalledTimes(1));
    expect(commands.profilesList).toHaveBeenCalledTimes(0);
  });

  it("ignore a stale mods response", async () => {
    let resolveOld!: (v: unknown) => void;
    const mod = (id: string) => ({ id, name: id, version: "1", authors: [], category: null, enabled: true, patch_count: 0, installed_versions: [], is_workspace_linked: false, has_config: false, load_priority: 50 });
    vi.mocked(commands.modsList)
      .mockImplementationOnce(() => new Promise((r) => (resolveOld = r)) as never)
      .mockImplementationOnce(() => ok({ status: "ready", data: [mod("new")] }) as never);
    const first = mods.load();
    await mods.load();
    resolveOld({ status: "ok", data: { status: "ready", data: [mod("old")] } });
    await first;
    expect(mods.list.status === "ready" && mods.list.data.map((m) => m.id)).toEqual(["new"]);
  });

});

describe("load order store", () => {

  it("canLaunch waits for a ready resolution unless launching vanilla", async () => {
    app.startupDone = true;
    profiles.list = [summary("p1", true)];
    await loadOrder.load();
    expect(prelaunch.canLaunch).toBe(true);

    let resolveRefresh!: (v: unknown) => void;
    vi.mocked(commands.loadOrderGet).mockImplementationOnce(() => new Promise((r) => (resolveRefresh = r)) as never);
    const refresh = loadOrder.load();
    expect(prelaunch.canLaunch).toBe(false);
    setVanillaActive(true);
    expect(prelaunch.canLaunch).toBe(true);
    setVanillaActive(false);
    resolveRefresh({ status: "ok", data: { status: "ready", data: resolution("x") } });
    await refresh;
    expect(prelaunch.canLaunch).toBe(true);
    profiles.list = [];
  });

});

describe("profiles store", () => {

  it("reloads the list and active document on a profiles event", async () => {
    vi.mocked(commands.profilesList).mockImplementationOnce(() => ok([summary("p1", true)]) as never);
    emitMock({ type: "invalidated", scope: "profiles" });
    await vi.waitFor(() => expect(profiles.active?.id).toBe("p1"));
    expect(commands.profilesList).toHaveBeenCalledTimes(1);
  });

});

describe("selection store", () => {
  const order = ["a", "b", "c", "d", "e"];

  it("range selects every id between focused and target in order", () => {
    selection.clear();
    selection.select("b", "replace", order);
    selection.select("d", "range", order);
    expect([...selection.selected]).toEqual(["b", "c", "d"]);
    selection.select("a", "range", order);
    expect([...selection.selected]).toEqual(["a", "b"]);
  });

});

