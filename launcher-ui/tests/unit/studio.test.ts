import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { dedent, matchText, payloadContext, slugId } from "../../src/lib/engine/studio";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: string, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });

const GAME = "function a()\n    one()\n    two()\nend\nfunction b()\n    one()\nend\n";

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    studioGameFiles: vi.fn(() => ok({ game_ready: true, files: [{ path: "main.lua", lines: 7, changed_by: 0 }] })),
    studioPatches: vi.fn(() => ok({ patches: [], hash: "h1", mod_id: "radio", long_form: false })),
    studioPatchIds: vi.fn(() => ok([])),
    studioGameFile: vi.fn((path: string) => ok({ path, text: GAME, with_mods: false, runs: [] })),
    studioMatches: vi.fn((_p: string, lines: string) => ok({ count: lines.includes("one") ? 2 : 1, lines: [2] })),
    studioPreview: vi.fn(() => ok({ target: "main.lua", text: GAME, changed: [], outcome: { kind: "applied", matched: 1, expected: null, messages: [] }, others: [], compile_error: null, compile_checked: true, mod_in_base: false })),
    studioSave: vi.fn(() => ok({ at: { file: "qm.toml", form: "short", kind: "pattern", index: 0 }, hash: "h2", feature_added: false })),
    studioRemove: vi.fn(() => ok("h3")),
  },
}));

import { commands } from "../../src/lib/bindings";
import { PREVIEW_DELAY_MS, studio } from "../../src/lib/stores/studio.svelte";

describe("studio helpers", () => {
  it("removes the indentation lines share", () => {
    expect(dedent("    a()\n        b()\n\n    end")).toBe("a()\n    b()\n\nend");
    expect(dedent("x")).toBe("x");
  });

  it("makes ids from names", () => {
    expect(slugId("radio", "Log radio calls!")).toBe("radio:log_radio_calls");
    expect(slugId("", "  Two  words ")).toBe("two_words");
  });

  it("reads match counts with a tone", () => {
    expect(matchText(0)).toEqual({ text: "Found nowhere in the file", tone: "danger" });
    expect(matchText(1).tone).toBe("ok");
    expect(matchText(3)).toEqual({ text: "Found in 3 places", tone: "warn" });
  });

  it("shows the game's lines around the payload by position", () => {
    const text = "l1\nl2\nl3\nl4\nl5\nl6";
    const sel = { from: 3, to: 3 };
    expect(payloadContext(text, sel, "after", 2)).toEqual({ above: ["l2", "l3"], below: ["l4", "l5"] });
    expect(payloadContext(text, sel, "before", 2)).toEqual({ above: ["l1", "l2"], below: ["l3", "l4"] });
    expect(payloadContext(text, sel, "at", 2)).toEqual({ above: ["l1", "l2"], below: ["l4", "l5"] });
    expect(payloadContext(text, null, "after")).toEqual({ above: [], below: [] });
  });
});

describe("studio store", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    studio.reset();
    await studio.load("Radio");
    await studio.openFile("main.lua");
  });

  afterEach(() => vi.useRealTimers());

  it("chooses lines, extends and shrinks them, and counts their places", async () => {
    studio.select({ from: 2, to: 2 });
    await vi.advanceTimersByTimeAsync(0);
    expect(studio.selectedText).toBe("    one()");
    expect(commands.studioMatches).toHaveBeenLastCalledWith("main.lua", "    one()", false);
    expect(studio.matches?.count).toBe(2);
    studio.extend();
    expect(studio.selection).toEqual({ from: 2, to: 3 });
    studio.extend(true);
    expect(studio.selection).toEqual({ from: 1, to: 3 });
    studio.shrink();
    expect(studio.selection).toEqual({ from: 1, to: 2 });
    studio.shrink(true);
    studio.shrink(true);
    expect(studio.selection).toEqual({ from: 2, to: 2 });
    // Clamped to the file.
    studio.select({ from: 99, to: 0 });
    expect(studio.selection).toEqual({ from: 1, to: 8 });
  });

  it("a new pattern patch takes the chosen lines, dedented, and the id follows the name", async () => {
    studio.select({ from: 2, to: 3 });
    studio.newPatch("pattern");
    expect(studio.draft?.pattern).toBe("one()\ntwo()");
    expect(studio.draft?.target).toEqual(["main.lua"]);
    expect(studio.draft?.id).toBe("radio:");
    studio.update({ name: "Count calls" });
    expect(studio.draft?.id).toBe("radio:count_calls");
    studio.update({ id: "radio:mine" });
    studio.update({ name: "Other" });
    expect(studio.draft?.id).toBe("radio:mine");
    expect(studio.dirty).toBe(true);
  });

  it("works the preview out after the form rests, dropping older answers", async () => {
    studio.newPatch("pattern");
    studio.update({ name: "A" });
    studio.update({ name: "AB" });
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS - 1);
    expect(commands.studioPreview).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(commands.studioPreview).toHaveBeenCalledTimes(1);
    expect(studio.preview?.outcome.kind).toBe("applied");

    let release: (v: unknown) => void = () => {};
    vi.mocked(commands.studioPreview).mockImplementationOnce(() => new Promise((r) => (release = r)) as never);
    studio.update({ payload: "x()" });
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS);
    studio.update({ payload: "y()" });
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS);
    const latest = studio.preview;
    release({ status: "ok", data: { ...latest, outcome: { kind: "no_match", matched: 0, expected: null, messages: [] } } });
    await vi.advanceTimersByTimeAsync(0);
    expect(studio.preview?.outcome.kind).toBe("applied");
  });

  it("saves with the hash it read and reads the list again; a conflict keeps the draft", async () => {
    studio.newPatch("pattern");
    studio.update({ name: "A", payload: "x()" });
    expect(await studio.save()).toBe(true);
    expect(vi.mocked(commands.studioSave).mock.calls[0][3]).toBe("h1");
    expect(studio.editing).toEqual({ file: "qm.toml", form: "short", kind: "pattern", index: 0 });
    expect(studio.dirty).toBe(false);
    expect(commands.studioPatches).toHaveBeenCalledTimes(2);

    vi.mocked(commands.studioSave).mockImplementationOnce(() => err("conflict", "qm.toml changed on disk since it was read.") as never);
    studio.update({ payload: "y()" });
    expect(await studio.save()).toBe(false);
    expect(studio.dirty).toBe(true);
    expect(studio.draft?.payload).toBe("y()");
  });

  it("opening an existing patch selects its lines in the file", async () => {
    await studio.edit({
      at: { file: "qm.toml", form: "short", kind: "pattern", index: 0 },
      draft: {
        kind: "pattern",
        id: "radio:b",
        name: "B",
        group: "",
        target: ["main.lua"],
        pattern: "function b()",
        position: "after",
        payload: "x()",
        match_indent: true,
        times: null,
        requires: [],
        before: [],
        after: [],
        on_failure: "",
        source: [],
        load_before: "",
      },
      editable: true,
      hash: "h1",
    });
    expect(studio.selection).toEqual({ from: 5, to: 5 });
    expect(studio.dirty).toBe(false);
  });
});
