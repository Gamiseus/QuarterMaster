import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { QmEvent } from "../../src/lib/bindings";
import { onEvent } from "../../src/lib/events";
import { installMockBackend } from "../../src/lib/mock/backend";

beforeEach(() => {
  vi.stubEnv("VITE_MOCK", "1");
});

afterEach(() => {
  delete window.__qmMockInit;
  vi.useRealTimers();
  vi.unstubAllEnvs();
});

describe("mock backend", () => {
  it("mock_profile_write_reloads_the_simulation_like_the_service", async () => {
    installMockBackend();
    vi.useFakeTimers();
    const seen: QmEvent[] = [];
    const off = onEvent((e) => seen.push(e));
    await expect(invoke("simulation_get")).resolves.toMatchObject({ status: "ready" });
    await invoke("stacking_set", { mode: "load_order" });
    // The write cleared the simulation: loading until the new one lands with another event.
    await expect(invoke("simulation_get")).resolves.toEqual({ status: "loading" });
    vi.advanceTimersByTime(0);
    expect(seen.filter((e) => e.type === "invalidated").map((e) => e.type === "invalidated" && e.scope)).toEqual(["profiles", "load_order", "mods"]);
    await expect(invoke("simulation_get")).resolves.toEqual({ status: "loading" });
    vi.advanceTimersByTime(100);
    off();
    expect(seen.filter((e) => e.type === "invalidated").length).toBe(4);
    expect(seen.at(-1)).toEqual({ type: "invalidated", scope: "load_order" });
    await expect(invoke("simulation_get")).resolves.toMatchObject({ status: "ready" });
  });

});
