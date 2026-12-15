import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ErrorKind, FixStatus, PatchSnapshot } from "../../src/lib/bindings";
import { fix, view } from "./fix-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: ErrorKind, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    fixesList: vi.fn(),
    fixesImport: vi.fn(),
    fixUndo: vi.fn(() => ok(null)),
    fixUndoPreview: vi.fn(),
    fixSetPaused: vi.fn(),
    fixAccept: vi.fn(),
    noticeDismiss: vi.fn(() => ok(null)),
    gluePatchRemove: vi.fn(() => ok(null)),
    patchOrderReset: vi.fn(() => ok(null)),
    patchSetEnabled: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import {
  attentionCounts, attentionLines, badgeOf, canReview, dateText, lineDiff, provenanceText, reviewActions, sectionOf, snapshotParts,
  statusNote, whereText,
} from "../../src/lib/patches/fixlist";
import { fixes, legacyRemoval } from "../../src/lib/stores/fixes.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";

const status = (s: FixStatus) => fix({ status: s });

const summary = (id: string, is_active: boolean) => ({
  id, name: id, description: "", enabled_count: 0, is_active, linked_save_profile_id: "s", updated_at: "", is_builtin: false,
});

beforeEach(() => {
  vi.clearAllMocks();
  fixes.reset();
  profiles.list = [];
});

describe("fixes store", () => {
  it("loads the fixes and drops an answer that a newer request overtook", async () => {
    let first!: (v: unknown) => void;
    vi.mocked(commands.fixesList)
      .mockImplementationOnce(() => new Promise((r) => (first = r)) as never)
      .mockImplementationOnce(() => ok(view([fix({ id: "new" })])));
    const slow = fixes.load();
    await fixes.load();
    first({ status: "ok", data: view([fix({ id: "old" })]) });
    await slow;
    expect(fixes.list.map((f) => f.id)).toEqual(["new"]);
  });

  it("an error is kept until Retry loads again", async () => {
    vi.mocked(commands.fixesList).mockImplementationOnce(() => err("io", "disk gone"));
    await expect(fixes.load()).rejects.toThrow("disk gone");
    expect(fixes.view).toEqual({ status: "error", message: "disk gone" });
    expect(fixes.list).toEqual([]);
    vi.mocked(commands.fixesList).mockImplementationOnce(() => ok(view([fix()])));
    await fixes.load();
    expect(fixes.view.status).toBe("ready");
  });

  it("one profile write (profiles and load_order) reloads once; other scopes do not", async () => {
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([])));
    fixes.handle({ type: "invalidated", scope: "profiles" });
    fixes.handle({ type: "invalidated", scope: "load_order" });
    fixes.handle({ type: "invalidated", scope: "mods" } as never);
    await Promise.resolve();
    await Promise.resolve();
    expect(commands.fixesList).toHaveBeenCalledTimes(1);
  });

  it("reloads when the suggestions are ready", async () => {
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([])));
    fixes.handle({ type: "invalidated", scope: "fixes" });
    await Promise.resolve();
    await Promise.resolve();
    expect(commands.fixesList).toHaveBeenCalledTimes(1);
  });

  it("finds fixes by conflict and by patch", async () => {
    const a = fix({ id: "a", provenance: { created_at: "", source: "resolver", conflict_id: "c1" } });
    const b = fix({ id: "b", kind: "order", patch: { patch_id: "ai-targeting", mod_id: "ai-tweaks", name: null, mod_name: null }, related: [{ patch_id: "gmenu:menu-hotkeys", mod_id: "gmenu", name: null, mod_name: null }] });
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([a, b])));
    await fixes.load();
    expect(fixes.forConflict("c1").map((f) => f.id)).toEqual(["a"]);
    expect(fixes.forConflict("c2")).toEqual([]);
    expect(fixes.forPatch("menu-hotkeys", "gmenu").map((f) => f.id)).toEqual(["a", "b"]);
    expect(fixes.forPatch("ai-targeting").map((f) => f.id)).toEqual(["b"]);
  });

  it("never shows another profile's fixes: an answer for the profile before a switch reads as loading", async () => {
    profiles.list = [summary("p1", true), summary("p2", false)];
    const old = fix({ id: "old", status: { state: "suspended", reason: "x" } });
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([old])));
    await fixes.load();
    expect(fixes.list.map((f) => f.id)).toEqual(["old"]);
    expect(fixes.attention.total).toBe(1);
    // Switched: the badge, the pre-launch warnings and "Resolved by" drop the old rows at once.
    profiles.list = [summary("p1", false), summary("p2", true)];
    expect(fixes.view.status).toBe("loading");
    expect(fixes.list).toEqual([]);
    expect(fixes.attention.total).toBe(0);
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([fix({ id: "new" })], { profile_id: "p2" })));
    await fixes.load();
    expect(fixes.list.map((f) => f.id)).toEqual(["new"]);
  });

  it("is refreshing while a reload runs, and keeps the last answer of the same profile", async () => {
    profiles.list = [summary("p1", true)];
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([fix()])));
    await fixes.load();
    let resolve!: (v: unknown) => void;
    vi.mocked(commands.fixesList).mockImplementationOnce(() => new Promise((r) => (resolve = r)) as never);
    const reload = fixes.load();
    expect(fixes.refreshing).toBe(true);
    expect(fixes.view.status).toBe("ready");
    resolve({ status: "ok", data: view([]) });
    await reload;
    expect(fixes.refreshing).toBe(false);
    expect(fixes.list).toEqual([]);
  });

  it("Not now lasts for the profile it was put off in", () => {
    profiles.list = [summary("p1", true), summary("p2", false)];
    fixes.putOff("stale:fx_1");
    expect([...fixes.later]).toEqual(["stale:fx_1"]);
    profiles.list = [summary("p1", false), summary("p2", true)];
    expect([...fixes.later]).toEqual([]);
    fixes.putOff("follow:fx_2");
    profiles.list = [summary("p1", true), summary("p2", false)];
    expect([...fixes.later]).toEqual([]);
  });

  it("takes out a legacy row with the command that made it", async () => {
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view([], { migrated: false })));
    const legacy = (over: Parameters<typeof fix>[0]) => fix({ legacy: true, source: "migrated", ...over });
    const copy = legacy({ id: "legacy:glue_patches:0", kind: "adjusted_copy", glue_id: "glue_halt" });
    const rule = legacy({ id: "legacy:patch_order:0", kind: "order", patch: { patch_id: "ai-targeting", mod_id: "ai", name: null, mod_name: null } });
    const off = legacy({ id: "legacy:disabled_patches:0" });
    expect(legacyRemoval(copy)?.text).toBe("Remove");
    expect(legacyRemoval(rule)?.text).toBe("Reset");
    expect(legacyRemoval(off)?.text).toBe("Turn back on");
    expect(legacyRemoval(legacy({ kind: "priority" }))).toBeNull();
    expect(legacyRemoval(legacy({ kind: "mod_order", patch: null }))).toBeNull();
    expect(legacyRemoval(fix({ kind: "adjusted_copy", glue_id: "g" }))).toBeNull();
    await fixes.removeLegacy(copy);
    expect(commands.gluePatchRemove).toHaveBeenCalledWith("glue_halt");
    await fixes.removeLegacy(rule);
    expect(commands.patchOrderReset).toHaveBeenCalledWith("ai-targeting");
    await fixes.removeLegacy(off);
    expect(commands.patchSetEnabled).toHaveBeenCalledWith("menu-hotkeys", true);
    expect(commands.fixesList).toHaveBeenCalledTimes(3);
  });

  it("counts what warns before a launch", async () => {
    const list = [
      status({ state: "needs_review", reasons: ["x"] }),
      status({ state: "needs_review", reasons: ["y"] }),
      status({ state: "suspended", reason: "z" }),
      status({ state: "fell_back", sites: 1, reason: "GCore is off" }),
      status({ state: "waiting", mods: ["gcore"] }),
      status({ state: "active" }),
    ];
    vi.mocked(commands.fixesList).mockImplementation(() => ok(view(list)));
    await fixes.load();
    expect(fixes.attention).toEqual({ needsReview: 2, suspended: 1, fellBack: 1, total: 4 });
    expect(attentionLines(attentionCounts(list))).toEqual(["2 fixes need review", "1 fix is suspended", "1 fix uses its own line"]);
    expect(attentionLines(attentionCounts([]))).toEqual([]);
  });
});

describe("fix rows", () => {
  it("badges, sections and notes", () => {
    expect(badgeOf(fix())).toEqual({ tone: "ok", text: "Working" });
    expect(badgeOf(status({ state: "needs_review", reasons: [] }))).toEqual({ tone: "warn", text: "Needs review" });
    expect(badgeOf(status({ state: "fell_back", sites: 1, reason: "" }))).toEqual({ tone: "warn", text: "Uses its own line" });
    expect(badgeOf(status({ state: "suspended", reason: "" }))).toEqual({ tone: "danger", text: "Suspended" });
    expect(badgeOf(status({ state: "waiting", mods: [] }))).toEqual({ tone: "neutral", text: "Waiting" });
    expect(badgeOf(status({ state: "paused" }))).toEqual({ tone: "neutral", text: "Paused" });
    expect(badgeOf(status({ state: "rebound", from: "a", to: "b" }))).toEqual({ tone: "info", text: "Re-bound" });
    expect(badgeOf(fix({ status: { state: "followed" }, related: [{ patch_id: "x", mod_id: "gcore", name: null, mod_name: "GCore" }] }))).toEqual({
      tone: "info", text: "Updated to follow GCore",
    });
    expect(sectionOf(status({ state: "waiting", mods: [] }))).toBe("attention");
    expect(sectionOf(status({ state: "paused" }))).toBe("working");
    expect(whereText(fix())).toBe("scripts/ui/keys.lua · Hotkeys (GMenu)");
    expect(statusNote(fix())).toBeNull();
    expect(statusNote(fix({ status: { state: "waiting", mods: ["gcore"] }, status_text: "Waiting for GCore" }))).toBe("Waiting for GCore");
    expect(canReview(status({ state: "needs_review", reasons: [] }))).toBe(true);
    expect(canReview(fix({ legacy: true, status: { state: "needs_review", reasons: [] } }))).toBe(false);
    expect(canReview(fix())).toBe(false);
    expect(reviewActions(fix())).toEqual({ keep: "Keep it off", undo: "Turn it back on", then: "accept" });
    expect(reviewActions(fix({ kind: "order" }))).toEqual({ keep: "Keep this fix", undo: "Remove fix", then: "accept" });
    // Several patches could be the one: pick which.
    const cands = [{ patch_id: "a", mod_id: "m", name: null, mod_name: null }];
    expect(reviewActions(fix({ candidates: cands }))).toEqual({ keep: "Use this patch", undo: "Turn it back on", then: "rebind" });
    // An Anchor fix on its own line: pick a new line; a working one is kept.
    const fell = { state: "fell_back", sites: 1, reason: "Uses its own line" } as const;
    expect(reviewActions(fix({ kind: "anchor", status: fell }))).toEqual({ keep: "Pick a new line...", undo: "Remove fix", then: "repick" });
    expect(reviewActions(fix({ kind: "anchor" }))).toEqual({ keep: "Keep this fix", undo: "Remove fix", then: "accept" });
  });

  it("says where a fix came from", () => {
    expect(dateText("2026-11-07T23:30:00Z")).toBe("7 Nov");
    expect(dateText("nope")).toBe("");
    expect(provenanceText(fix({ provenance: { created_at: "2026-11-07T10:00:00Z", source: "resolver", conflict_id: "c" } }))).toBe(
      "From the conflict in scripts/ui/keys.lua, 7 Nov",
    );
    expect(provenanceText(fix({ provenance: { created_at: "2026-11-07T10:00:00Z", source: "migrated" } }))).toBe("Carried over from an earlier version");
    expect(provenanceText(fix())).toBe("Made when you turned a patch off, 7 Nov");
  });

  it("diffs a snapshot against the patch now", () => {
    expect(lineDiff("a\nb\nc", "a\nx\nc")).toEqual([
      { kind: "same", text: "a" },
      { kind: "removed", text: "b" },
      { kind: "added", text: "x" },
      { kind: "same", text: "c" },
    ]);
    expect(lineDiff("", "new")).toEqual([{ kind: "added", text: "new" }]);
    const snap = (payload: string, times: number | null = 1): PatchSnapshot => ({
      kind: "pattern", pattern: "keys.menu", payload, position: "after", times, mod_version: null, taken_at: "",
    });
    expect(snapshotParts(snap("a"), snap("a"))).toEqual([]);
    expect(snapshotParts(snap("a"), snap("b", null)).map((p) => p.label)).toEqual(["The code it adds", "How many times"]);
  });
});
