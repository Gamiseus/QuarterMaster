import { screen } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { call, QmCommandError } from "../../src/lib/api";
import type { ErrorKind, JobId, JobKind, QmEvent } from "../../src/lib/bindings";
import { game } from "../../src/lib/stores/game.svelte";
import { jobs } from "../../src/lib/stores/jobs.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import Toasts from "../../src/components/Toasts.svelte";
import { renderWithTooltips } from "./harness/render";

let nextId = 1000;
const freshId = (): JobId => nextId++;

function progress(id: JobId, kind: JobKind, value: number, label = "Working"): void {
  jobs.handle({ type: "job_progress", id, kind, progress: value, label });
}

function finish(id: JobId, kind: JobKind, output: string | null, error: { kind: ErrorKind; message: string } | null = null): void {
  const e: QmEvent = {
    type: "job_finished",
    id,
    kind,
    output,
    error: error ? { ...error, details: null } : null,
  };
  jobs.handle(e);
}

const tick = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  toasts.items = [];
  game.banner = null;
});

describe("jobs", () => {
  it("when_finished_resolves_late_subscriber", async () => {
    const id = freshId();
    finish(id, "warm_mods", "done");
    await expect(jobs.whenFinished(id)).resolves.toBe("done");

    const later = freshId();
    const p = jobs.whenFinished(later);
    finish(later, "warm_mods", "out");
    await expect(p).resolves.toBe("out");
  });

  it("when_finished_rejects_with_error", async () => {
    const id = freshId();
    const p = jobs.whenFinished(id);
    finish(id, "simulation", null, { kind: "io", message: "Disk full." });
    await expect(p).rejects.toBeInstanceOf(QmCommandError);
    await expect(p).rejects.toMatchObject({ kind: "io", message: "Disk full." });
  });

  it("track_shows_progress_then_success_toast", async () => {
    renderWithTooltips(Toasts);
    const id = freshId();
    progress(id, "mod_import", 0.1);
    const p = jobs.track(id, { label: "Importing mod", success: (out) => `Imported ${out}.` });
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0]).toMatchObject({ tone: "progress", jobId: id, message: "Importing mod" });
    await tick();
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("10");
    expect(screen.queryByRole("button", { name: /cancel/i })).toBeNull();
    progress(id, "mod_import", 0.6);
    await tick();
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("60");

    finish(id, "mod_import", "Medics");
    await expect(p).resolves.toBe("Medics");
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0]).toMatchObject({ tone: "info", message: "Imported Medics." });
  });

  it("track_error_skips_generic_toast", async () => {
    const id = freshId();
    const p = jobs.track(id, { label: "Warming", success: () => "Warm." });
    finish(id, "warm_mods", null, { kind: "io", message: "Could not read." });
    await expect(p).rejects.toMatchObject({ kind: "io" });
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0]).toMatchObject({ tone: "error", message: "Could not read." });

    // Untracked jobs of other kinds still get the generic error toast.
    finish(freshId(), "warm_mods", null, { kind: "io", message: "Untracked failure." });
    expect(toasts.items.map((t) => t.message)).toContain("Untracked failure.");
  });

  it("track_game_running_sets_banner", async () => {
    const id = freshId();
    const p = jobs.track(id, { label: "Installing", success: () => "Installed." });
    finish(id, "catalog_install", null, { kind: "game_running", message: "Close the game first." });
    await expect(p).rejects.toMatchObject({ kind: "game_running" });
    expect(game.banner).toBe("Close the game first.");
    expect(toasts.items).toHaveLength(0);
  });

  it("track_network_error_offers_retry", async () => {
    let retried = 0;
    const id = freshId();
    const p = jobs.track(id, { label: "Checking", success: () => "Checked.", retry: () => retried++ });
    finish(id, "updates_refresh", null, { kind: "network", message: "Offline." });
    await expect(p).rejects.toMatchObject({ kind: "network" });
    const toast = toasts.items.at(-1);
    expect(toast).toMatchObject({ tone: "error", message: "Offline." });
    expect(toast?.action?.label).toBe("Retry");
    toast?.action?.run();
    expect(retried).toBe(1);
  });

  it("track_after_early_finish_shows_one_toast", async () => {
    const id = freshId();
    finish(id, "mod_import", null, { kind: "invalid_input", message: "No qm.toml." });
    expect(toasts.items).toHaveLength(0);
    await expect(jobs.track(id, { label: "Importing", success: () => "Imported." })).rejects.toMatchObject({
      kind: "invalid_input",
    });
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0]).toMatchObject({ tone: "error", message: "No qm.toml." });

    const ok = freshId();
    finish(ok, "catalog_install", "x");
    await expect(jobs.track(ok, { label: "Installing", success: () => "Installed." })).resolves.toBe("x");
    expect(toasts.items).toHaveLength(2);
    expect(toasts.items[1]).toMatchObject({ tone: "info", message: "Installed." });
  });

  it("call_expected_kind_skips_toast", async () => {
    const failing = (kind: ErrorKind) =>
      Promise.resolve({ status: "error" as const, error: { kind, message: `${kind} failed`, details: null } });
    await expect(call(failing("invalid_input"), { expect: ["invalid_input"] })).rejects.toMatchObject({
      kind: "invalid_input",
    });
    await expect(call(failing("game_running"), { expect: ["game_running"] })).rejects.toMatchObject({
      kind: "game_running",
    });
    expect(toasts.items).toHaveLength(0);
    expect(game.banner).toBeNull();
    await expect(call(failing("io"), { expect: ["invalid_input"] })).rejects.toMatchObject({ kind: "io" });
    expect(toasts.items).toHaveLength(1);
  });
});

describe("toast timers", () => {
  it("a replaced toast is not closed by the earlier toast's timer", () => {
    vi.useFakeTimers();
    try {
      toasts.items = [];
      const id = toasts.info("Saved.");
      vi.advanceTimersByTime(3000);
      toasts.replace(id, { tone: "error", message: "Could not save.", details: null });
      vi.advanceTimersByTime(4000);
      // The info toast's 5 s timer has passed; the error must stay until dismissed.
      expect(toasts.items.map((t) => t.message)).toEqual(["Could not save."]);
      toasts.replace(id, { tone: "info", message: "Saved again.", details: null });
      vi.advanceTimersByTime(4999);
      expect(toasts.items).toHaveLength(1);
      vi.advanceTimersByTime(1);
      expect(toasts.items).toHaveLength(0);
    } finally {
      vi.useRealTimers();
    }
  });
});
